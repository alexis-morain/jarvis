// The harness folder (#372, #518): where Claude Code, OpenCode, Vibe and Antigravity keep their
// files, and how Nemos points them at one folder. Port of harnais-store.js: the state the settings
// screen shows, the environment each harness is started with, and the move of the folder
// (copy → verify → switch → dated archive, a junction on Windows and a symlink elsewhere).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use crate::js::string;

/// The harnesses Nemos knows how to point at one folder (harnais-store.js `HARNESS`).
pub const HARNESS: [(&str, &str, Option<&str>); 4] = [
    ("claude-code", "Claude Code", Some("CLAUDE_CONFIG_DIR")),
    ("opencode", "OpenCode", Some("OPENCODE_CONFIG_DIR")),
    ("vibe", "Mistral Vibe", Some("VIBE_HOME")),
    ("antigravity", "Antigravity", None),
];

const MAX_PATH: usize = 500;

/// What the settings keep (harnais-store.js `cleanSettings`).
pub fn clean_settings(raw: Option<&Value>) -> Value {
    let empty = Map::new();
    let r = match raw {
        Some(Value::Object(o)) => o,
        _ => &empty,
    };
    let dir = match r.get("dir") {
        Some(Value::String(s)) if !s.trim().is_empty() && s.trim().chars().count() <= MAX_PATH => {
            s.trim().to_owned()
        }
        _ => String::new(),
    };
    let hs = r.get("harnesses").and_then(Value::as_object);
    let mut harnesses = Map::new();
    for (id, _, env_var) in HARNESS {
        let Some(e) = hs.and_then(|h| h.get(id)).and_then(Value::as_object) else {
            continue;
        };
        if e.get("redirected") != Some(&Value::Bool(true)) {
            continue;
        }
        let mut out = Map::new();
        out.insert("redirected".to_owned(), Value::Bool(true));
        out.insert(
            "source".to_owned(),
            Value::String(
                e.get("source")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
            ),
        );
        out.insert(
            "envVar".to_owned(),
            Value::String(
                e.get("envVar")
                    .and_then(Value::as_str)
                    .filter(|v| Some(*v) == env_var)
                    .unwrap_or("")
                    .to_owned(),
            ),
        );
        out.insert(
            "envValue".to_owned(),
            Value::String(
                e.get("envValue")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
            ),
        );
        out.insert(
            "archive".to_owned(),
            Value::String(
                e.get("archive")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
            ),
        );
        out.insert(
            "at".to_owned(),
            Value::String(
                e.get("at")
                    .and_then(Value::as_str)
                    .map(|s| s.chars().take(32).collect())
                    .unwrap_or_default(),
            ),
        );
        // the user's own folder, pointed at as it was: going back never moves it
        if e.get("adopted") == Some(&Value::Bool(true)) {
            out.insert("adopted".to_owned(), Value::Bool(true));
        }
        harnesses.insert(id.to_owned(), Value::Object(out));
    }
    let read_skills = r.get("readSkills") == Some(&Value::Bool(true));
    json!({ "dir": dir, "harnesses": harnesses, "readSkills": read_skills })
}

pub fn clean_settings_from(v: &Value) -> Value {
    let _ = string(Some(v));
    clean_settings(Some(v))
}

fn home_of(env: &HashMap<String, String>) -> String {
    env.get("HOME")
        .or_else(|| env.get("USERPROFILE"))
        .cloned()
        .unwrap_or_default()
}

fn join(a: &str, b: &str) -> String {
    Path::new(a).join(b).to_string_lossy().to_string()
}

/// The harness's own folder, before any redirection (harnais-store.js `defaultDirOf`).
pub fn default_dir_of(id: &str, env: &HashMap<String, String>) -> String {
    let home = home_of(env);
    match id {
        "claude-code" => env
            .get("CLAUDE_CONFIG_DIR")
            .cloned()
            .unwrap_or_else(|| join(&home, ".claude")),
        "opencode" => env.get("OPENCODE_CONFIG_DIR").cloned().unwrap_or_else(|| {
            let base = env
                .get("XDG_CONFIG_HOME")
                .cloned()
                .unwrap_or_else(|| join(&home, ".config"));
            join(&base, "opencode")
        }),
        "vibe" => env
            .get("VIBE_HOME")
            .cloned()
            .unwrap_or_else(|| join(&home, ".vibe")),
        "antigravity" => {
            if cfg!(windows) {
                let app_data = env
                    .get("APPDATA")
                    .cloned()
                    .unwrap_or_else(|| join(&join(&home, "AppData"), "Roaming"));
                join(&app_data, "Antigravity IDE")
            } else {
                join(&join(&home, ".gemini"), "antigravity-ide")
            }
        }
        _ => String::new(),
    }
}

fn exists_dir(f: &str) -> bool {
    std::fs::metadata(f).map(|m| m.is_dir()).unwrap_or(false)
}

fn is_link(f: &str) -> bool {
    std::fs::symlink_metadata(f)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
}

fn record(settings: &Value, id: &str) -> Option<Value> {
    clean_settings(Some(settings))
        .get("harnesses")
        .and_then(|h| h.get(id))
        .cloned()
}

/// The folder the harnesses are pointed at, or the Nemos folder by default.
pub fn effective_dir(data_dir: &Path, harnais: &Value) -> String {
    let dir = string(clean_settings(Some(harnais)).get("dir"));
    if !dir.is_empty() {
        dir
    } else {
        data_dir.join("harnais").to_string_lossy().to_string()
    }
}

/// What the harness settings screen shows (harnais-store.js `state`).
pub fn state(data_dir: &Path, harnais: &Value, env: &HashMap<String, String>) -> Value {
    let clean = clean_settings(Some(harnais));
    let dir = string(clean.get("dir"));
    let effective = effective_dir(data_dir, harnais);
    let harnesses: Vec<Value> = HARNESS
        .iter()
        .map(|(id, label, env_var)| {
            let r = record(harnais, id);
            let origin = default_dir_of(id, env);
            let redirected = r
                .as_ref()
                .and_then(|r| r.get("redirected"))
                .and_then(Value::as_bool)
                == Some(true);
            let source = if redirected {
                r.as_ref()
                    .map(|r| string(r.get("envValue")))
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| origin.clone())
            } else {
                origin.clone()
            };
            json!({
                "id": id,
                "label": label,
                "envVar": env_var.map(|v| json!(v)).unwrap_or(Value::Null),
                "origin": origin,
                "source": source,
                "target": Path::new(&effective).join(id).to_string_lossy(),
                "redirected": redirected,
                "detected": exists_dir(&origin) || redirected,
                "at": r.map(|r| string(r.get("at"))).unwrap_or_default()
            })
        })
        .collect();
    json!({
        "dir": dir, "effectiveDir": effective, "harnesses": harnesses,
        "readSkills": clean.get("readSkills").cloned().unwrap_or(json!(false))
    })
}

/// The environment one harness is started with (harnais-store.js `envFor`).
pub fn env_for(settings: &Value, id: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let Some((_, _, env_var)) = HARNESS.iter().find(|(h, _, _)| *h == id) else {
        return out;
    };
    let Some(env_var) = env_var else {
        return out;
    };
    let Some(r) = record(settings, id) else {
        return out;
    };
    if r.get("redirected").and_then(Value::as_bool) != Some(true) {
        return out;
    }
    // Claude Code also keeps ~/.claude.json next to its folder: a link leads to the same files
    if id == "claude-code" {
        let source = string(r.get("source"));
        let env_value = string(r.get("envValue"));
        if is_link(&source) && same_file(&source, &env_value) {
            return out;
        }
    }
    let value = string(r.get("envValue"));
    if !value.is_empty() {
        out.insert((*env_var).to_owned(), value);
    }
    out
}

fn same_file(a: &str, b: &str) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

/// Every harness's environment, plus the extra ones (harnais-store.js `envAll`).
pub fn env_all(settings: &Value, extra: HashMap<String, String>) -> HashMap<String, String> {
    let mut out = extra;
    for (id, _, _) in HARNESS {
        for (k, v) in env_for(settings, id) {
            out.insert(k, v);
        }
    }
    out
}

/// The process environment, with the harness variables applied.
pub fn process_env(data_dir: &Path) -> HashMap<String, String> {
    env_all(&harnais_of(data_dir), std::env::vars().collect())
}

// --------------------------------------------------------------------------
// Moving the folders: copy → verify → switch → archive, and the way back (#372, #518)
// --------------------------------------------------------------------------

fn stamp() -> String {
    chrono::Local::now().format("%Y%m%d%H%M%S").to_string()
}

/// A dated name next to the original, never one already taken.
fn aside(f: &Path) -> PathBuf {
    let base = format!("{}.nemos-archive-{}", f.to_string_lossy(), stamp());
    let mut out = PathBuf::from(&base);
    let mut n = 1;
    while out.exists() {
        out = PathBuf::from(format!("{base}-{n}"));
        n += 1;
    }
    out
}

fn remove_tree(f: &Path) {
    let _ = std::fs::remove_dir_all(f);
}

/// Every file of `src` is copied into `dst` (a link to something inside `src` lives in `live`).
pub fn copy_tree(src: &Path, dst: &Path, live: &Path) -> std::io::Result<(u64, u64)> {
    let mut files = 0u64;
    let mut bytes = 0u64;
    copy_walk(src, dst, src, live, &mut files, &mut bytes)?;
    Ok((files, bytes))
}

fn copy_walk(
    from: &Path,
    to: &Path,
    src: &Path,
    live: &Path,
    files: &mut u64,
    bytes: &mut u64,
) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let a = entry.path();
        let b = to.join(entry.file_name());
        let meta = std::fs::symlink_metadata(&a)?;
        if meta.file_type().is_symlink() {
            copy_link(&a, &b, src, live);
        } else if meta.is_dir() {
            copy_walk(&a, &b, src, live, files, bytes)?;
        } else if meta.is_file() {
            std::fs::copy(&a, &b)?;
            *files += 1;
            *bytes += meta.len();
        }
    }
    Ok(())
}

/// A skill kept elsewhere and linked here stays a link; one that cannot be made is left out.
fn copy_link(a: &Path, b: &Path, src: &Path, live: &Path) {
    let Ok(target) = std::fs::read_link(a) else {
        return;
    };
    let resolved = if target.is_absolute() {
        target.clone()
    } else {
        a.parent()
            .map(|p| p.join(&target))
            .unwrap_or(target.clone())
    };
    let to = match resolved.strip_prefix(src) {
        Ok(rest) => live.join(rest),
        Err(_) => resolved.clone(),
    };
    let dir = std::fs::metadata(a).map(|m| m.is_dir()).unwrap_or(false);
    let _ = create_link(&to, b, dir);
}

/// A directory link: a junction on Windows (no administrator needed), a symlink elsewhere.
pub fn create_link(target: &Path, link: &Path, dir: bool) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        if dir {
            // `mklink /J` makes a junction, which does not need a privilege
            let out = std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J"])
                .arg(link)
                .arg(target)
                .output()?;
            if out.status.success() {
                return Ok(());
            }
            return std::os::windows::fs::symlink_dir(target, link);
        }
        std::os::windows::fs::symlink_file(target, link)
    }
    #[cfg(not(windows))]
    {
        let _ = dir;
        std::os::unix::fs::symlink(target, link)
    }
}

/// Every file of `src` is in `dst` with the same size, and `dst` holds nothing more.
pub fn verify_tree(src: &Path, dst: &Path) -> Option<String> {
    let list = |root: &Path| -> std::io::Result<std::collections::HashMap<String, u64>> {
        let mut out = std::collections::HashMap::new();
        fn walk(
            dir: &Path,
            rel: &str,
            out: &mut std::collections::HashMap<String, u64>,
        ) -> std::io::Result<()> {
            for entry in std::fs::read_dir(dir)? {
                let entry = entry?;
                let f = entry.path();
                let r = if rel.is_empty() {
                    entry.file_name().to_string_lossy().to_string()
                } else {
                    format!("{rel}/{}", entry.file_name().to_string_lossy())
                };
                let meta = std::fs::symlink_metadata(&f)?;
                if meta.file_type().is_symlink() {
                    continue;
                }
                if meta.is_dir() {
                    walk(&f, &r, out)?;
                } else if meta.is_file() {
                    out.insert(r, meta.len());
                }
            }
            Ok(())
        }
        walk(root, "", &mut out)?;
        Ok(out)
    };
    let a = match list(src) {
        Ok(a) => a,
        Err(e) => return Some(format!("dossier source illisible : {e}")),
    };
    let b = match list(dst) {
        Ok(b) => b,
        Err(e) => return Some(format!("dossier copié illisible : {e}")),
    };
    for (r, size) in &a {
        if b.get(r) != Some(size) {
            return Some(format!("fichier différent ou manquant : {r}"));
        }
    }
    for r in b.keys() {
        if !a.contains_key(r) {
            return Some(format!("fichier en trop dans la copie : {r}"));
        }
    }
    None
}

/// A dated copy of a config file Nemos is about to touch.
fn backup_file(data_dir: &Path, f: &Path) -> String {
    if !f.exists() {
        return String::new();
    }
    let dir = data_dir.join("harnais-backups");
    let _ = std::fs::create_dir_all(&dir);
    let name = f
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut dst = dir.join(format!("{name}.{}.bak", stamp()));
    let mut n = 1;
    while dst.exists() {
        dst = dir.join(format!("{name}.{}.{n}.bak", stamp()));
        n += 1;
    }
    if std::fs::copy(f, &dst).is_ok() {
        dst.to_string_lossy().to_string()
    } else {
        String::new()
    }
}

/// The harness part of the raw settings (server.js `readRawSettings().harnais`).
pub(crate) fn harnais_of(data_dir: &Path) -> Value {
    crate::settings::read_raw_settings(data_dir)
        .get("harnais")
        .cloned()
        .unwrap_or_else(|| json!({}))
}

fn save_harnais(data_dir: &Path, harnais: &Value) -> Result<(), String> {
    // a dated copy of the settings before Nemos touches the harness folders (#372)
    let _ = backup_file(data_dir, &data_dir.join("reglages.json"));
    crate::settings::change_raw_settings(data_dir, |mut raw| {
        let mut next = harnais.clone();
        // the moves only know the folders: the choice to read the skills is kept
        if next.get("readSkills").is_none() {
            next["readSkills"] = json!(reads_skills(&raw["harnais"]));
        }
        raw["harnais"] = next;
        raw
    })
}

/// Whether Nemos also uses the skills kept by the other tools, where they are (#731).
pub fn reads_skills(harnais: &Value) -> bool {
    harnais.get("readSkills") == Some(&Value::Bool(true))
}

pub fn set_read_skills(data_dir: &Path, on: bool) -> Value {
    let mut next = clean_settings(Some(&harnais_of(data_dir)));
    next["readSkills"] = json!(on);
    if let Err(e) = save_harnais(data_dir, &next) {
        return json!({ "error": e });
    }
    json!({ "ok": true, "readSkills": on })
}

fn harness_of(id: &str) -> Option<(&'static str, &'static str, Option<&'static str>)> {
    HARNESS.iter().find(|(h, _, _)| *h == id).copied()
}

/// Where a harness's files live now: the Nemos folder once redirected, its own folder before.
pub(crate) fn source_of(settings: &Value, id: &str, env: &HashMap<String, String>) -> String {
    match record(settings, id) {
        Some(r) if r.get("redirected").and_then(Value::as_bool) == Some(true) => {
            let v = string(r.get("envValue"));
            if v.is_empty() {
                default_dir_of(id, env)
            } else {
                v
            }
        }
        _ => default_dir_of(id, env),
    }
}

/// Why a folder cannot be the common one, or "" (harnais-store.js `validateDir`).
pub fn validate_dir(
    data_dir: &Path,
    harnais: &Value,
    env: &HashMap<String, String>,
    dir: &str,
) -> String {
    let d = dir.trim();
    if d.is_empty() || d.chars().count() > MAX_PATH {
        return "Chemin de dossier vide ou trop long.".to_owned();
    }
    let p = Path::new(d);
    if !p.is_absolute() {
        let example = if cfg!(windows) {
            "D:\\Nemos\\harnais"
        } else {
            "/home/moi/Nemos/harnais"
        };
        return format!("Donne un chemin complet (ex. {example}).");
    }
    if p.parent().is_none() {
        return "Ce dossier est la racine du disque : choisis un sous-dossier.".to_owned();
    }
    let home = home_of(env);
    if !home.is_empty() && crate::app_code::absolutize(d) == crate::app_code::absolutize(&home) {
        return "Ce dossier est ton dossier personnel : choisis un sous-dossier.".to_owned();
    }
    let _ = data_dir;
    for (id, label, _) in HARNESS {
        let src = crate::app_code::absolutize(&source_of(harnais, id, env));
        let w = crate::app_code::absolutize(d);
        // already moved into this very folder
        if record(harnais, id).is_some() && src.parent() == Some(w.as_path()) {
            continue;
        }
        if src == w {
            return format!("Ce dossier est celui de {label} : choisis-en un autre.");
        }
        if w.starts_with(&src) || src.starts_with(&w) {
            return format!(
                "Ce dossier empiète sur le dossier de {label} ({}).",
                src.to_string_lossy()
            );
        }
    }
    String::new()
}

/// Saves the chosen folder (the files move when a harness is pointed at it).
pub fn set_dir(data_dir: &Path, env: &HashMap<String, String>, dir: &str) -> Value {
    let harnais = harnais_of(data_dir);
    let err = validate_dir(data_dir, &harnais, env, dir);
    if !err.is_empty() {
        return json!({ "error": err });
    }
    let d = dir.trim().to_owned();
    let prev = clean_settings(Some(&harnais));
    if let Err(e) = save_harnais(
        data_dir,
        &json!({ "dir": d, "harnesses": prev.get("harnesses").cloned().unwrap_or_else(|| json!({})) }),
    ) {
        return json!({ "error": e });
    }
    json!({ "ok": true, "dir": d })
}

/// Points one harness at the common folder (harnais-store.js `redirect`).
pub fn redirect(data_dir: &Path, env: &HashMap<String, String>, id: &str) -> Value {
    let Some((hid, label, env_var)) = harness_of(id) else {
        return json!({ "error": "Outil de code inconnu." });
    };
    let harnais = harnais_of(data_dir);
    let dir = {
        let d = string(clean_settings(Some(&harnais)).get("dir"));
        if d.is_empty() {
            data_dir.join("harnais").to_string_lossy().to_string()
        } else {
            d
        }
    };
    let target = Path::new(&dir).join(hid);
    let r = record(&harnais, hid);
    let repoint = r
        .as_ref()
        .map(|r| {
            r.get("redirected").and_then(Value::as_bool) == Some(true)
                && !string(r.get("envValue")).is_empty()
                && !string(r.get("source")).is_empty()
        })
        .unwrap_or(false);
    let link_path = if repoint {
        string(r.as_ref().and_then(|r| r.get("source")))
    } else {
        default_dir_of(hid, env)
    };
    let from = if repoint {
        string(r.as_ref().and_then(|r| r.get("envValue")))
    } else {
        link_path.clone()
    };
    if repoint
        && crate::app_code::absolutize(&from)
            == crate::app_code::absolutize(&target.to_string_lossy())
    {
        return json!({ "ok": true, "already": true, "target": target.to_string_lossy() });
    }
    if target.is_dir()
        && std::fs::read_dir(&target)
            .map(|d| d.count() > 0)
            .unwrap_or(false)
    {
        return json!({ "error": format!("Le dossier de destination existe déjà et n'est pas vide : {}", target.to_string_lossy()) });
    }
    let prev = clean_settings(Some(&harnais));
    let mut harnesses = prev
        .get("harnesses")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    if repoint && !Path::new(&from).is_dir() {
        harnesses.insert(
            hid.to_owned(),
            json!({ "redirected": true, "source": link_path, "envVar": env_var.unwrap_or(""), "envValue": target.to_string_lossy(), "archive": r.as_ref().map(|r| string(r.get("archive"))).unwrap_or_default(), "at": at }),
        );
        if let Err(e) = save_harnais(data_dir, &json!({ "dir": dir, "harnesses": harnesses })) {
            return json!({ "error": e });
        }
        return json!({ "ok": true, "copied": false, "target": target.to_string_lossy() });
    }
    if !repoint && !Path::new(&from).is_dir() {
        if hid == "claude-code" {
            let _ = std::fs::create_dir_all(&target);
            if let Some(parent) = Path::new(&link_path).parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = create_link(&target, Path::new(&link_path), true);
        }
        if let Some(ev) = env_var {
            harnesses.insert(
                hid.to_owned(),
                json!({ "redirected": true, "source": link_path, "envVar": ev, "envValue": target.to_string_lossy(), "archive": "", "at": at }),
            );
            if let Err(e) = save_harnais(data_dir, &json!({ "dir": dir, "harnesses": harnesses })) {
                return json!({ "error": e });
            }
            return json!({ "ok": true, "copied": false, "target": target.to_string_lossy() });
        }
        return json!({ "error": format!("Dossier introuvable : {link_path}") });
    }
    if !link_path.is_empty() {
        let d_abs = crate::app_code::absolutize(&dir);
        let from_abs = crate::app_code::absolutize(&from);
        if d_abs.starts_with(&from_abs) {
            return json!({ "error": format!("Le dossier commun est à l'intérieur du dossier de {label}.") });
        }
    }
    // 1. copy (never move)
    let copied = match copy_tree(Path::new(&from), &target, Path::new(&link_path)) {
        Ok(c) => c,
        Err(e) => {
            remove_tree(&target);
            return json!({ "error": format!("Copie impossible : {e}") });
        }
    };
    // 2. verify
    if let Some(bad) = verify_tree(Path::new(&from), &target) {
        remove_tree(&target);
        return json!({ "error": format!("Vérification échouée, rien n'a changé ({bad}).") });
    }
    // 3. switch: the old content becomes a dated archive next to itself, never deleted
    let archive = aside(Path::new(&from));
    let had_link = repoint && is_link(&link_path);
    if let Err(e) = switch_folder(&from, &archive, &link_path, had_link) {
        remove_tree(&target);
        return json!({ "error": format!("Archivage impossible, rien n'a changé : {e}") });
    }
    // 4. the old location now points at the Nemos folder
    if let Err(e) = create_link(&target, Path::new(&link_path), true) {
        // roll back: the archive goes back where it was, and the old link too
        let _ = std::fs::rename(&archive, &from);
        if repoint && had_link {
            let _ = create_link(Path::new(&from), Path::new(&link_path), true);
        }
        remove_tree(&target);
        return json!({ "error": format!("Lien impossible, retour en arrière fait : {e}") });
    }
    harnesses.insert(
        hid.to_owned(),
        json!({ "redirected": true, "source": link_path, "envVar": env_var.unwrap_or(""), "envValue": target.to_string_lossy(), "archive": archive.to_string_lossy(), "at": at }),
    );
    if let Err(e) = save_harnais(data_dir, &json!({ "dir": dir, "harnesses": harnesses })) {
        return json!({ "error": e });
    }
    json!({
        "ok": true, "copied": true, "files": copied.0,
        "target": target.to_string_lossy(), "archive": archive.to_string_lossy()
    })
}

/// "Revenir en arrière": the harness's folder is a real one again, where it was.
pub fn restore(data_dir: &Path, env: &HashMap<String, String>, id: &str) -> Value {
    let Some((hid, _label, _)) = harness_of(id) else {
        return json!({ "error": "Outil de code inconnu." });
    };
    let settings = harnais_of(data_dir);
    let Some(r) = record(&settings, hid) else {
        return json!({ "error": "Cet outil de code est déjà à son emplacement d'origine." });
    };
    let source = string(r.get("source"));
    if source.is_empty() {
        return json!({ "error": "Cet outil de code est déjà à son emplacement d'origine." });
    }
    let link = is_link(&source);
    if !link
        && Path::new(&source).is_dir()
        && std::fs::read_dir(&source)
            .map(|d| d.count() > 0)
            .unwrap_or(false)
    {
        return json!({ "error": format!("Un autre dossier existe déjà à l'emplacement d'origine, rien n'a changé : {source}") });
    }
    let env_value = string(r.get("envValue"));
    let archive = string(r.get("archive"));
    if r.get("adopted") == Some(&Value::Bool(true)) {
        return leave(data_dir, &settings, hid, &source, link, &archive);
    }
    let from = if Path::new(&env_value).is_dir() {
        env_value.clone()
    } else if Path::new(&archive).is_dir() {
        archive.clone()
    } else {
        String::new()
    };
    let back = PathBuf::from(format!("{source}.nemos-retour-{}", stamp()));
    let mut files = 0u64;
    if !from.is_empty() {
        match copy_tree(Path::new(&from), &back, Path::new(&source)) {
            Ok(c) => files = c.0,
            Err(e) => {
                remove_tree(&back);
                return json!({ "error": format!("Copie impossible : {e}") });
            }
        }
        if let Some(bad) = verify_tree(Path::new(&from), &back) {
            remove_tree(&back);
            return json!({ "error": format!("Vérification échouée, rien n'a changé ({bad}).") });
        }
    }
    let moved = if from == env_value && !from.is_empty() {
        Some(aside(Path::new(&from)))
    } else {
        None
    };
    if let Err(e) = switch_back(&source, link, &from, moved.as_deref(), &back) {
        if let Some(a) = &moved {
            let _ = std::fs::rename(a, &from);
        }
        remove_tree(&back);
        return json!({ "error": format!("Retour impossible, rien n'a changé. Ferme {id}, puis réessaie ({e}).") });
    }
    let mut harnesses = clean_settings(Some(&settings))
        .get("harnesses")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    harnesses.remove(hid);
    let dir = string(clean_settings(Some(&settings)).get("dir"));
    if let Err(e) = save_harnais(data_dir, &json!({ "dir": dir, "harnesses": harnesses })) {
        return json!({ "error": e });
    }
    let _ = env;
    json!({ "ok": true, "files": files, "source": source, "archive": moved.map(|a| a.to_string_lossy().to_string()).unwrap_or_default() })
}

/// Removes the link itself, never what is behind it. Windows takes a junction for a folder.
fn remove_link(link: &Path) -> std::io::Result<()> {
    if cfg!(windows) {
        std::fs::remove_dir(link).or_else(|_| std::fs::remove_file(link))
    } else {
        std::fs::remove_file(link)
    }
}

/// The names under which a folder gathered by hand may keep a harness.
fn kept_in(dir: &Path, hid: &str) -> Option<PathBuf> {
    let short = hid.trim_end_matches("-code");
    [
        hid.to_owned(),
        format!(".{hid}"),
        short.to_owned(),
        format!(".{short}"),
    ]
    .iter()
    .map(|n| dir.join(n))
    .find(|p| std::fs::read_dir(p).is_ok_and(|mut d| d.next().is_some()))
}

/// Points one harness at a folder that already holds its files: nothing is copied, and what the
/// harness had is set aside next to it, dated.
fn adopt_one(
    data_dir: &Path,
    env: &HashMap<String, String>,
    dir: &str,
    hid: &str,
    env_var: Option<&str>,
    target: &Path,
) -> Value {
    let harnais = harnais_of(data_dir);
    let old = record(&harnais, hid);
    let link_path = old
        .as_ref()
        .map(|r| string(r.get("source")))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default_dir_of(hid, env));
    if same_file(&link_path, &target.to_string_lossy()) {
        return json!({ "ok": true, "already": true });
    }
    let link = Path::new(&link_path);
    let before = std::fs::read_link(link)
        .ok()
        .filter(|_| is_link(&link_path));
    let mut archive = old
        .as_ref()
        .map(|r| string(r.get("archive")))
        .unwrap_or_default();
    let mut moved = None;
    let ready = if before.is_some() {
        remove_link(link)
    } else if link.is_dir() {
        let a = aside(link);
        std::fs::rename(link, &a).map(|()| {
            archive = a.to_string_lossy().to_string();
            moved = Some(a);
        })
    } else {
        link.parent().map_or(Ok(()), std::fs::create_dir_all)
    };
    if let Err(e) = ready {
        return json!({ "error": format!("Archivage impossible, rien n'a changé : {e}") });
    }
    if let Err(e) = create_link(target, link, true) {
        if let Some(a) = &moved {
            let _ = std::fs::rename(a, link);
        } else if let Some(b) = &before {
            let _ = create_link(b, link, true);
        }
        return json!({ "error": format!("Lien impossible, retour en arrière fait : {e}") });
    }
    let at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let mut next = clean_settings(Some(&harnais));
    next["dir"] = json!(dir);
    next["harnesses"][hid] = json!({
        "redirected": true, "adopted": true, "source": link_path, "envVar": env_var.unwrap_or(""),
        "envValue": target.to_string_lossy(), "archive": archive, "at": at
    });
    if let Err(e) = save_harnais(data_dir, &next) {
        return json!({ "error": e });
    }
    json!({ "ok": true, "target": target.to_string_lossy(), "archive": archive })
}

/// The way back from `adopt_one`: the link goes, the harness's own folder returns.
fn leave(
    data_dir: &Path,
    harnais: &Value,
    hid: &str,
    source: &str,
    link: bool,
    archive: &str,
) -> Value {
    let back = || -> std::io::Result<()> {
        if link {
            remove_link(Path::new(source))?;
        } else if Path::new(source).is_dir() {
            std::fs::remove_dir(source)?;
        }
        if Path::new(archive).is_dir() {
            std::fs::rename(archive, source)?;
        }
        Ok(())
    };
    if let Err(e) = back() {
        return json!({ "error": format!("Retour impossible, rien n'a changé. Ferme {hid}, puis réessaie ({e}).") });
    }
    let mut next = clean_settings(Some(harnais));
    if let Some(h) = next["harnesses"].as_object_mut() {
        h.remove(hid);
    }
    if let Err(e) = save_harnais(data_dir, &next) {
        return json!({ "error": e });
    }
    json!({ "ok": true, "files": 0, "source": source, "archive": "" })
}

/// "J'ai déjà un dossier commun": the harnesses found in it are pointed there, the others are left
/// alone. A folder that only holds skills is kept too: Nemos reads them.
pub fn adopt(data_dir: &Path, env: &HashMap<String, String>, dir: &str) -> Value {
    let d = Path::new(dir.trim());
    if !dir.trim().is_empty() && !d.is_dir() {
        return json!({ "error": "Ce dossier n'existe pas." });
    }
    let err = validate_dir(data_dir, &harnais_of(data_dir), env, dir);
    if !err.is_empty() {
        return json!({ "error": err });
    }
    let found: Vec<_> = HARNESS
        .iter()
        .filter_map(|(hid, _, ev)| kept_in(d, hid).map(|t| (*hid, *ev, t)))
        .collect();
    let skills = crate::harness_import::folder_skills(d).len();
    if found.is_empty() && skills == 0 {
        return json!({ "error": "Ce dossier ne contient ni skill, ni dossier d'un outil (claude-code, opencode, vibe, antigravity)." });
    }
    let first = set_dir(data_dir, env, dir);
    if first.get("error").is_some() {
        return first;
    }
    let mut results = Map::new();
    for (hid, ev, target) in found {
        let r = adopt_one(data_dir, env, dir.trim(), hid, ev, &target);
        results.insert(hid.to_owned(), r);
    }
    json!({ "ok": true, "dir": dir.trim(), "results": results, "skills": skills })
}

/// Renames the old folder to its archive (the old junction only, never the folder behind it).
fn switch_folder(
    from: &str,
    archive: &Path,
    link_path: &str,
    had_link: bool,
) -> std::io::Result<()> {
    if had_link {
        remove_link(Path::new(link_path))?;
    }
    std::fs::rename(from, archive)
}

/// Puts the harness's real folder back where it was, from the Nemos folder or the archive.
fn switch_back(
    source: &str,
    link: bool,
    from: &str,
    moved: Option<&Path>,
    back: &Path,
) -> std::io::Result<()> {
    if link {
        remove_link(Path::new(source))?;
    } else if Path::new(source).is_dir() {
        let _ = std::fs::remove_dir(source);
    }
    if let Some(a) = moved {
        std::fs::rename(from, a)?;
    }
    if !from.is_empty() {
        std::fs::rename(back, source)?;
    }
    Ok(())
}

/// The "Migrer vers ce dossier" button: the folder is saved, then every harness found is pointed there.
pub fn migrate_all(data_dir: &Path, env: &HashMap<String, String>, dir: &str) -> Value {
    let first = set_dir(data_dir, env, dir);
    if first.get("error").is_some() {
        return first;
    }
    let mut results = serde_json::Map::new();
    for (hid, _, _) in HARNESS {
        let harnais = harnais_of(data_dir);
        let r = record(&harnais, hid);
        let src = source_of(&harnais, hid, env);
        let target = Path::new(dir.trim()).join(hid);
        if r.as_ref()
            .map(|r| r.get("redirected").and_then(Value::as_bool) == Some(true))
            .unwrap_or(false)
            && crate::app_code::absolutize(&src)
                == crate::app_code::absolutize(&target.to_string_lossy())
        {
            results.insert(hid.to_owned(), json!({ "ok": true, "already": true }));
            continue;
        }
        if r.is_none() && !Path::new(&src).is_dir() {
            results.insert(hid.to_owned(), json!({ "ok": true, "absent": true }));
            continue;
        }
        results.insert(hid.to_owned(), redirect(data_dir, env, hid));
    }
    json!({ "ok": true, "dir": dir.trim(), "results": results })
}

/// The choice made at installation (NEMOS_HARNAIS_DIR), kept on the first launch only.
pub fn first_run(data_dir: &Path, env: &HashMap<String, String>, dir: &str) -> bool {
    let d = dir.trim();
    let settings = harnais_of(data_dir);
    if d.is_empty() || !string(clean_settings(Some(&settings)).get("dir")).is_empty() {
        return false;
    }
    if !validate_dir(data_dir, &settings, env, d).is_empty() {
        return false;
    }
    set_dir(data_dir, env, d).get("ok").and_then(Value::as_bool) == Some(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_clean_folder() {
        let raw = json!({ "dir": "  ", "harnesses": { "claude-code": { "redirected": true, "envValue": "/tmp/x" } } });
        let c = clean_settings(Some(&raw));
        assert_eq!(string(c.get("dir")), "");
        assert_eq!(
            string(
                c.get("harnesses")
                    .and_then(|h| h.get("claude-code"))
                    .and_then(|e| e.get("envValue"))
            ),
            "/tmp/x"
        );
    }

    #[test]
    fn finds_the_default_folder() {
        let mut env = HashMap::new();
        env.insert("HOME".to_owned(), "/home/moi".to_owned());
        assert!(default_dir_of("claude-code", &env).ends_with(".claude"));
        assert!(default_dir_of("vibe", &env).ends_with(".vibe"));
        assert!(default_dir_of("opencode", &env).ends_with("opencode"));
    }

    #[test]
    fn refuses_a_relative_or_nested_folder() {
        let d = tempfile::tempdir().unwrap();
        let mut env = HashMap::new();
        env.insert("HOME".to_owned(), d.path().to_string_lossy().to_string());
        let settings = json!({});
        assert!(!validate_dir(d.path(), &settings, &env, "relatif").is_empty());
        assert!(!validate_dir(d.path(), &settings, &env, "").is_empty());
        let home = d.path().to_string_lossy().to_string();
        assert!(!validate_dir(d.path(), &settings, &env, &home).is_empty());
        let ok = d.path().join("harnais");
        assert!(validate_dir(d.path(), &settings, &env, &ok.to_string_lossy()).is_empty());
    }

    #[test]
    fn copies_and_verifies_a_tree() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("src");
        let dst = d.path().join("dst");
        std::fs::create_dir_all(src.join("sub")).unwrap();
        std::fs::write(src.join("a.txt"), "a").unwrap();
        std::fs::write(src.join("sub/b.txt"), "bb").unwrap();
        let (files, _) = copy_tree(&src, &dst, &src).unwrap();
        assert_eq!(files, 2);
        assert!(verify_tree(&src, &dst).is_none());
        std::fs::write(dst.join("extra.txt"), "x").unwrap();
        assert!(verify_tree(&src, &dst).is_some());
    }

    fn write(f: PathBuf, text: &str) {
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, text).unwrap();
    }

    fn home_env(d: &Path) -> HashMap<String, String> {
        HashMap::from([(
            "HOME".to_owned(),
            d.join("home").to_string_lossy().to_string(),
        )])
    }

    #[test]
    fn shares_a_harness_and_brings_it_back() {
        let d = tempfile::tempdir().unwrap();
        let (data, env) = (d.path().join("data"), home_env(d.path()));
        let own = d.path().join("home/.claude");
        write(own.join("skills/a/SKILL.md"), "a");
        let dir = d.path().join("commun").to_string_lossy().to_string();
        set_read_skills(&data, true);
        let r = migrate_all(&data, &env, &dir);
        assert_eq!(r["results"]["claude-code"]["ok"], true, "{r}");
        assert!(is_link(&own.to_string_lossy()));
        assert!(reads_skills(&harnais_of(&data)));
        // the same folder again: nothing to do, and no refusal
        let r = migrate_all(&data, &env, &dir);
        assert_eq!(r["results"]["claude-code"]["already"], true, "{r}");
        write(own.join("skills/b/SKILL.md"), "b");
        let r = restore(&data, &env, "claude-code");
        assert_eq!(r["ok"], true, "{r}");
        assert!(!is_link(&own.to_string_lossy()));
        assert!(own.join("skills/a/SKILL.md").is_file() && own.join("skills/b/SKILL.md").is_file());
        assert!(record(&harnais_of(&data), "claude-code").is_none());
    }

    #[test]
    fn points_at_a_folder_already_gathered_and_never_moves_it() {
        let d = tempfile::tempdir().unwrap();
        let (data, env) = (d.path().join("data"), home_env(d.path()));
        let own = d.path().join("home/.claude");
        write(own.join("mine.md"), "mine");
        let dir = d.path().join("commun");
        write(dir.join("claude/skills/a/SKILL.md"), "a");
        let r = adopt(&data, &env, &dir.to_string_lossy());
        assert_eq!(r["results"]["claude-code"]["ok"], true, "{r}");
        assert!(r["results"].get("opencode").is_none());
        assert!(own.join("skills/a/SKILL.md").is_file() && !own.join("mine.md").exists());
        let r = restore(&data, &env, "claude-code");
        assert_eq!(r["ok"], true, "{r}");
        assert!(own.join("mine.md").is_file() && !own.join("skills").exists());
        assert!(dir.join("claude/skills/a/SKILL.md").is_file());
    }

    #[test]
    fn refuses_a_folder_with_nothing_to_use() {
        let d = tempfile::tempdir().unwrap();
        let (data, env) = (d.path().join("data"), home_env(d.path()));
        let dir = d.path().join("vide");
        std::fs::create_dir_all(&dir).unwrap();
        assert!(adopt(&data, &env, &dir.to_string_lossy())["error"].is_string());
        write(
            dir.join("relire/SKILL.md"),
            "---\nname: relire\n---\nRelis.",
        );
        assert_eq!(adopt(&data, &env, &dir.to_string_lossy())["skills"], 1);
    }

    #[test]
    fn keeps_the_redirection_in_the_settings() {
        let d = tempfile::tempdir().unwrap();
        let mut env = HashMap::new();
        env.insert(
            "HOME".to_owned(),
            d.path().join("home").to_string_lossy().to_string(),
        );
        let common = d.path().join("harnais");
        let r = set_dir(d.path(), &env, &common.to_string_lossy());
        assert_eq!(r.get("ok").and_then(Value::as_bool), Some(true));
        let harnais = crate::settings::read_raw_settings(d.path())
            .get("harnais")
            .cloned()
            .unwrap_or_else(|| json!({}));
        assert_eq!(
            string(state(d.path(), &harnais, &env).get("dir")),
            common.to_string_lossy()
        );
    }
}
