// Local file tools (local-files.js): the folder allow-list and every path refusal. Only inside the
// folders the user ticked; symbolic links, hidden files, system folders, network paths, MES_CLES.txt
// and Nemos's own data folder are refused. The file actions (list, search, read, rename, move,
// create a folder, undo) keep the same rules and the same French sentences as Node.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use chrono::{Local, SecondsFormat, TimeZone, Utc};
use regex::Regex;
use serde_json::{json, Value};
use unicode_normalization::UnicodeNormalization;

use crate::file_text;

/// Where a "delete" moves the file, inside the same allowed folder.
pub const TRASH: &str = "_A trier";
pub const MAX_OPS: usize = 200;
pub const MAX_LIST: usize = 200;
pub const MAX_RESULTS: usize = 100;
pub const MAX_VISITS: usize = 5000;
pub const MAX_DEPTH: usize = 6;
pub const MAX_READ: usize = 20000;
/// Searching inside the files: how many are opened, how much of each, how long, and how many are shown.
const MAX_OPENED: usize = 2000;
const MAX_TEXT_READ: u64 = 2 * 1024 * 1024;
const MAX_SEARCH_TIME: Duration = Duration::from_secs(10);
const MAX_CONTENT_RESULTS: usize = 30;
const EXCERPT: usize = 240;

/// Extensions Nemos agrees to read as text.
pub const TEXT_EXT: &[&str] = &[
    ".txt",
    ".md",
    ".markdown",
    ".csv",
    ".tsv",
    ".json",
    ".log",
    ".xml",
    ".html",
    ".htm",
    ".yaml",
    ".yml",
    ".srt",
    ".vtt",
    ".rtf",
    ".ini",
    ".ics",
    ".vcf",
];

/// Why an allowed folder was refused, with the sentence shown to the user.
pub const ROOT_ERR: &[(&str, &str)] = &[
    ("chemin", "Chemin refusé : donne un dossier complet de cet ordinateur (pas d'adresse réseau)."),
    ("racine", "Un disque entier ne peut pas être autorisé : choisis un dossier."),
    ("accueil", "Ton dossier personnel entier ne peut pas être autorisé : choisis un dossier dedans (Téléchargements, Documents…)."),
    ("cache", "Les dossiers cachés ne peuvent pas être autorisés."),
    ("systeme", "Les dossiers du système ne peuvent pas être autorisés."),
    ("nemos", "Le dossier de données de Nemos ne peut pas être autorisé."),
    ("absent", "Ce dossier n'existe pas."),
];

fn root_error(why: &str) -> String {
    ROOT_ERR
        .iter()
        .find(|(k, _)| *k == why)
        .map(|(_, m)| (*m).to_owned())
        .unwrap_or_default()
}

/// The folder the tools must never touch, wherever it is.
fn blocked_name(name: &str) -> bool {
    let n = name.to_lowercase();
    n == "desktop.ini"
        || n == "thumbs.db"
        || n == "$recycle.bin"
        || n == "system volume information"
        || n == "icon"
        || n == "icon\r"
        || n.starts_with("mes_cles")
}

/// True when the platform compares paths without their case.
pub fn case_insensitive() -> bool {
    cfg!(any(windows, target_os = "macos"))
}

fn lower(p: &str) -> String {
    if case_insensitive() {
        p.to_lowercase()
    } else {
        p.to_owned()
    }
}

/// A lexical absolute path: `.` and `..` folded, no symlink followed (like `path.resolve`).
pub fn lexical_abs(p: &Path) -> PathBuf {
    let base = if p.is_absolute() {
        PathBuf::new()
    } else {
        std::env::current_dir().unwrap_or_default()
    };
    let joined = base.join(p);
    let mut prefix = String::new();
    let mut rooted = false;
    let mut parts: Vec<String> = Vec::new();
    for comp in joined.components() {
        match comp {
            std::path::Component::Prefix(pr) => {
                prefix = pr.as_os_str().to_string_lossy().into_owned();
                parts.clear();
            }
            std::path::Component::RootDir => {
                rooted = true;
                parts.clear();
            }
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                parts.pop();
            }
            std::path::Component::Normal(s) => parts.push(s.to_string_lossy().into_owned()),
        }
    }
    let sep = std::path::MAIN_SEPARATOR;
    let mut out = String::new();
    if !prefix.is_empty() {
        out.push_str(&prefix);
        if rooted {
            out.push(sep);
        }
    } else if rooted {
        out.push(sep);
    }
    out.push_str(&parts.join(&sep.to_string()));
    if out.is_empty() {
        out.push('.');
    }
    PathBuf::from(out)
}

/// `child` is `parent` or lives below it, compared lexically like Node's `path.relative`.
pub fn inside(child: &Path, parent: &Path) -> bool {
    let c = lower(&lexical_abs(child).to_string_lossy());
    let p = lower(&lexical_abs(parent).to_string_lossy());
    if c == p {
        return true;
    }
    let with_sep = format!("{p}{}", std::path::MAIN_SEPARATOR);
    c.starts_with(&with_sep)
}

fn segments(p: &str) -> Vec<String> {
    p.split(['/', '\\'])
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Node's `norm()`: lower-case, no accents, only letters, digits, `.` and `*`.
fn norm(t: &str) -> String {
    let lower = t.to_lowercase();
    let decomposed: String = lower.nfd().collect();
    let stripped: String = decomposed
        .chars()
        .filter(|c| !('\u{0300}'..='\u{036f}').contains(c))
        .collect();
    let cleaned: String = stripped
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '*' {
                c
            } else {
                ' '
            }
        })
        .collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `~/…` becomes an absolute path under the home folder.
pub fn home_dir() -> Option<PathBuf> {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var).map(PathBuf::from)
}

/// System folders: refused as an allowed folder, and anything inside them. The temp folder stays usable.
fn system_dirs() -> Vec<PathBuf> {
    let home = home_dir();
    let list: Vec<PathBuf> = if cfg!(windows) {
        [
            std::env::var("SystemRoot")
                .ok()
                .unwrap_or_else(|| "C:\\Windows".to_owned()),
            std::env::var("ProgramFiles").unwrap_or_default(),
            std::env::var("ProgramFiles(x86)").unwrap_or_default(),
            std::env::var("ProgramData").unwrap_or_default(),
            std::env::var("LOCALAPPDATA").unwrap_or_default(),
            std::env::var("APPDATA").unwrap_or_default(),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .chain(home.clone().map(|h| h.join("AppData")))
        .collect()
    } else if cfg!(target_os = "macos") {
        [
            "/System",
            "/Library",
            "/Applications",
            "/usr",
            "/bin",
            "/sbin",
            "/etc",
            "/private",
            "/var",
            "/opt",
            "/cores",
        ]
        .iter()
        .map(PathBuf::from)
        .chain(home.clone().map(|h| h.join("Library")))
        .collect()
    } else {
        [
            "/etc", "/usr", "/bin", "/sbin", "/lib", "/lib32", "/lib64", "/var", "/boot", "/proc",
            "/sys", "/dev", "/run", "/opt", "/root", "/snap", "/srv",
        ]
        .iter()
        .map(PathBuf::from)
        .collect()
    };
    list
}

fn real(p: &Path) -> Option<PathBuf> {
    std::fs::canonicalize(p).ok()
}

/// True when the path is a system folder or lives inside one; the temp folder is never one.
pub fn is_system(p: &Path) -> bool {
    let tmp = std::env::temp_dir();
    let tmp_real = real(&tmp).unwrap_or(tmp.clone());
    let r = real(p).unwrap_or_else(|| p.to_path_buf());
    if inside(&r, &tmp_real) || inside(p, &tmp) {
        return false;
    }
    system_dirs().iter().any(|d| {
        let dr = real(d).unwrap_or_else(|| d.clone());
        inside(p, d) || inside(&r, &dr) || inside(d, p) || inside(&dr, &r)
    })
}

/// True when the path lives in Nemos's own data folder.
pub fn in_data(p: &Path, data_dir: &Path) -> bool {
    if data_dir.as_os_str().is_empty() {
        return false;
    }
    let d = real(data_dir).unwrap_or_else(|| data_dir.to_path_buf());
    let r = real(p).unwrap_or_else(|| p.to_path_buf());
    inside(p, data_dir) || inside(&r, &d)
}

/// Network paths, control characters and Windows drive-relative paths.
pub fn unsafe_input(p: &str) -> bool {
    if p.is_empty() {
        return true;
    }
    if p.chars().any(|c| (c as u32) <= 0x1f) {
        return true;
    }
    if p.starts_with("\\\\") || p.starts_with("//") {
        return true;
    }
    let bytes: Vec<char> = p.chars().collect();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == ':' {
        let third = bytes.get(2);
        if third.is_some_and(|c| *c != '\\' && *c != '/') {
            return true;
        }
        // A second colon anywhere after the drive letter (Windows alternate data stream).
        if cfg!(windows) && p[2..].contains(':') {
            return true;
        }
    }
    false
}

/// Why a folder cannot be an allowed root, or `""`.
pub fn root_problem(p: &str, data_dir: &Path) -> String {
    if unsafe_input(p) || !Path::new(p).is_absolute() {
        return "chemin".to_owned();
    }
    let r = PathBuf::from(p);
    if r.parent().is_none() {
        return "racine".to_owned();
    }
    let home = home_dir();
    if let Some(home) = &home {
        if inside(home, &r)
            || (real(&r).is_some() && real(home).is_some_and(|hr| inside(&hr, &real(&r).unwrap())))
        {
            return "accueil".to_owned();
        }
    }
    let text = r.to_string_lossy().to_string();
    if segments(&text)
        .iter()
        .any(|s| s.starts_with('.') || blocked_name(s))
    {
        return "cache".to_owned();
    }
    if is_system(&r) {
        return "systeme".to_owned();
    }
    if in_data(&r, data_dir)
        || (!data_dir.as_os_str().is_empty()
            && (inside(data_dir, &r)
                || inside(
                    &real(data_dir).unwrap_or_else(|| data_dir.to_path_buf()),
                    &real(&r).unwrap_or_else(|| r.clone()),
                )))
    {
        return "nemos".to_owned();
    }
    String::new()
}

/// Cleans the list saved in actions.json. Returns `(roots, error)`.
pub fn clean_roots(list: &[String], data_dir: &Path) -> (Vec<PathBuf>, String) {
    let mut roots: Vec<PathBuf> = Vec::new();
    let mut error = String::new();
    for f in list {
        let p = f
            .trim()
            .trim_matches(['"', '\''])
            .chars()
            .take(400)
            .collect::<String>();
        if p.is_empty() {
            continue;
        }
        let mut why = root_problem(&p, data_dir);
        if why.is_empty() && !std::fs::metadata(&p).map(|m| m.is_dir()).unwrap_or(false) {
            why = "absent".to_owned();
        }
        if !why.is_empty() {
            error = root_error(&why);
            continue;
        }
        let r = PathBuf::from(&p);
        if !roots
            .iter()
            .any(|x| lower(&x.to_string_lossy()) == lower(&r.to_string_lossy()))
        {
            roots.push(r);
        }
    }
    roots.truncate(20);
    (roots, error)
}

/// Roots usable right now: still present and still acceptable.
pub fn live_roots(roots: &[PathBuf], data_dir: &Path) -> Vec<PathBuf> {
    roots
        .iter()
        .filter(|r| root_problem(&r.to_string_lossy(), data_dir).is_empty() && real(r).is_some())
        .cloned()
        .collect()
}

/// A checked path, inside one of the allowed folders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub path: PathBuf,
    pub root: PathBuf,
}

/// A caller's extra refusal (local-tools.js passes the folders and names it protects).
pub fn no_block(_p: &Path) -> String {
    String::new()
}

/// Turns what the model wrote into a checked path.
pub fn check(
    input: &str,
    roots: &[PathBuf],
    data_dir: &Path,
    base: Option<&Path>,
) -> Result<Checked, String> {
    check_blocked(input, roots, data_dir, base, &no_block)
}

/// Same as `check`, then the caller's own `blocked` rule (an empty string means allowed).
pub fn check_blocked(
    input: &str,
    roots: &[PathBuf],
    data_dir: &Path,
    base: Option<&Path>,
    blocked: &dyn Fn(&Path) -> String,
) -> Result<Checked, String> {
    let roots = live_roots(roots, data_dir);
    if roots.is_empty() {
        return Err(
            "Aucun dossier de fichiers autorisé : coche-en dans Réglages > Créateurs et plugins > Contrôle de l'ordinateur."
                .to_owned(),
        );
    }
    let mut p = input
        .trim()
        .trim_matches(['"', '\''])
        .chars()
        .take(500)
        .collect::<String>();
    if p.is_empty() {
        if let Some(b) = base {
            p = b.to_string_lossy().into_owned();
        }
    }
    if p.is_empty() {
        return Err("Il manque le fichier ou le dossier.".to_owned());
    }
    if unsafe_input(&p) {
        return Err("Chemin refusé (adresse réseau ou caractères interdits).".to_owned());
    }
    if p == "~" || p.starts_with("~/") || p.starts_with("~\\") {
        let Some(home) = home_dir() else {
            return Err("Chemin refusé (adresse réseau ou caractères interdits).".to_owned());
        };
        p = home
            .join(p[1..].trim_start_matches(['/', '\\']))
            .to_string_lossy()
            .into_owned();
    }
    let abs = if Path::new(&p).is_absolute() {
        PathBuf::from(&p)
    } else {
        let parts = segments(&p);
        let first = parts.first().cloned().unwrap_or_default();
        let by_name = roots
            .iter()
            .find(|r| {
                r.file_name()
                    .map(|n| norm(&n.to_string_lossy()) == norm(&first))
                    .unwrap_or(false)
            })
            .cloned()
            .or_else(|| {
                // "Téléchargements/facture.pdf" also finds the ticked Downloads folder.
                let want = alias_id(&norm(&first));
                if want.is_empty() {
                    return None;
                }
                let known = known_folders(data_dir);
                roots
                    .iter()
                    .find(|r| {
                        known.iter().any(|(id, p)| {
                            id == &want
                                && lower(&p.to_string_lossy()) == lower(&r.to_string_lossy())
                        })
                    })
                    .cloned()
            });
        match by_name {
            Some(root) => {
                let mut out = root;
                for s in &parts[1..] {
                    out.push(s);
                }
                out
            }
            None => match base {
                Some(b) => b.join(&p),
                None => {
                    let existing = roots
                        .iter()
                        .find(|r| r.join(&p).exists())
                        .cloned()
                        .unwrap_or_else(|| roots[0].clone());
                    existing.join(&p)
                }
            },
        }
    };
    let mut sorted = roots.clone();
    sorted.sort_by_key(|r| std::cmp::Reverse(r.to_string_lossy().len()));
    let Some(root) = sorted.into_iter().find(|r| inside(&abs, r)) else {
        let shown: String = input.trim().chars().take(80).collect();
        return Err(format!(
            "« {shown} » n'est pas dans tes dossiers de fichiers autorisés."
        ));
    };
    let rel = abs.strip_prefix(&root).unwrap_or(Path::new(""));
    let parts = segments(&rel.to_string_lossy());
    if parts
        .iter()
        .any(|s| s == ".." || s.starts_with('.') || blocked_name(s))
    {
        return Err("Fichier caché ou protégé : Nemos n'y touche pas.".to_owned());
    }
    // No symbolic link (nor Windows junction) anywhere below the root.
    let mut cur = root.clone();
    for s in &parts {
        cur.push(s);
        match std::fs::symlink_metadata(&cur) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(
                    "Lien symbolique refusé : Nemos ne suit pas les raccourcis de dossiers."
                        .to_owned(),
                )
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    // Then realpath must agree.
    let mut probe = abs.clone();
    loop {
        if probe.exists() {
            break;
        }
        match probe.parent() {
            Some(parent) if parent != probe => probe = parent.to_path_buf(),
            _ => break,
        }
    }
    let rp = real(&probe);
    let rr = real(&root);
    match (rp, rr) {
        (Some(rp), Some(rr)) if inside(&rp, &rr) => {}
        _ => {
            let shown: String = input.trim().chars().take(80).collect();
            return Err(format!(
                "« {shown} » sort de tes dossiers de fichiers autorisés."
            ));
        }
    }
    if in_data(&abs, data_dir) || is_system(&abs) {
        return Err("Dossier protégé : Nemos n'y touche pas.".to_owned());
    }
    let why = blocked(&abs);
    if !why.is_empty() {
        return Err(why);
    }
    Ok(Checked { path: abs, root })
}

/// `Téléchargements/facture.pdf` style label shown to the user.
pub fn label(p: &Path, root: &Path) -> String {
    let name = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    match p.strip_prefix(root) {
        Ok(rel) if !rel.as_os_str().is_empty() => {
            let rel = rel.to_string_lossy().replace('\\', "/");
            format!("{name}/{rel}")
        }
        _ => name,
    }
}

/// The names the file tools never touch, exported for the callers that need it.
pub fn is_blocked_name(name: &str) -> bool {
    name.starts_with('.') || blocked_name(name)
}

// ---- small helpers, same results as the JS ones ----

fn clip(s: &str, n: usize) -> String {
    s.trim().chars().take(n).collect()
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn ms_of(t: SystemTime) -> i64 {
    t.duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// "2026-12-20 09:12", the short date the cards show.
fn day_of(t: SystemTime) -> String {
    chrono::DateTime::<Utc>::from(t)
        .format("%Y-%m-%d %H:%M")
        .to_string()
}

/// ISO with milliseconds, like JavaScript's `toISOString`.
fn iso_of(t: SystemTime) -> String {
    chrono::DateTime::<Utc>::from(t).to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn size_text(n: u64) -> String {
    if n >= 1_048_576 {
        format!("{:.1}", n as f64 / 1_048_576.0).replace('.', ",") + " Mo"
    } else if n >= 1024 {
        format!("{} Ko", (n as f64 / 1024.0).round() as i64)
    } else {
        format!("{n} o")
    }
}

/// Node's `path.extname`: the last dot of the name, except a leading-dot-only name.
pub fn ext_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let chars: Vec<char> = base.chars().collect();
    let Some(dot) = chars.iter().rposition(|c| *c == '.') else {
        return String::new();
    };
    if chars.iter().all(|c| *c == '.') {
        return String::new();
    }
    if dot == 0 && !chars[1..].contains(&'.') {
        return String::new();
    }
    chars[dot..].iter().collect()
}

fn type_of(name: &str, dir: bool) -> String {
    if dir {
        return "dossier".to_owned();
    }
    let ext = ext_name(name).trim_start_matches('.').to_lowercase();
    if ext.is_empty() {
        "fichier".to_owned()
    } else {
        ext
    }
}

fn reserved_name(n: &str) -> bool {
    let low = n.to_lowercase();
    for base in ["con", "prn", "aux", "nul"] {
        if low == base || low.starts_with(&format!("{base}.")) {
            return true;
        }
    }
    for pref in ["com", "lpt"] {
        if let Some(rest) = low.strip_prefix(pref) {
            let mut it = rest.chars();
            if let Some(c) = it.next() {
                if c.is_ascii_digit() {
                    let after: String = it.collect();
                    if after.is_empty() || after.starts_with('.') {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// A new name the file tools agree to write: no separator, no reserved Windows name.
pub fn safe_name(name: &str) -> String {
    let nfc: String = name.nfc().collect();
    let mut spaced = String::new();
    let mut in_bad = false;
    for c in nfc.chars() {
        let bad =
            (c as u32) <= 0x1f || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*');
        if bad {
            if !in_bad {
                spaced.push(' ');
                in_bad = true;
            }
        } else {
            spaced.push(c);
            in_bad = false;
        }
    }
    let collapsed: String = spaced.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut n = collapsed
        .trim_matches(|c: char| c == '.' || c.is_whitespace())
        .to_owned();
    if reserved_name(&n) {
        n = format!("_{n}");
    }
    if n.chars().count() > 150 {
        let e: String = ext_name(&n).chars().take(12).collect();
        let keep = 150usize.saturating_sub(e.chars().count());
        n = n.chars().take(keep).collect::<String>() + &e;
    }
    if blocked_name(&n) {
        String::new()
    } else {
        n
    }
}

/// The action verb of a plan step, like `KIND[...]` in local-files.js.
fn kind_of(raw: &str) -> Option<&'static str> {
    let n = norm(raw);
    let mut key = String::new();
    let mut in_sep = false;
    for c in n.chars() {
        if c.is_ascii_lowercase() {
            key.push(c);
            in_sep = false;
        } else if !in_sep && !key.is_empty() {
            key.push(' ');
            in_sep = true;
        }
    }
    let key = key.trim_end();
    match key {
        "renommer" | "rename" => Some("rename"),
        "deplacer" | "move" | "ranger" => Some("move"),
        "creer dossier" | "creer" | "mkdir" | "dossier" => Some("mkdir"),
        "a trier" | "supprimer" | "corbeille" | "ecarter" | "delete" | "trash" => Some("trash"),
        _ => None,
    }
}

/// Two paths naming the same file (Node compares inode and device; realpath is close enough here).
fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

fn first_str(obj: &serde_json::Map<String, Value>, keys: &[&str]) -> String {
    for k in keys {
        if let Some(s) = obj.get(*k).and_then(Value::as_str) {
            if !s.is_empty() {
                return s.to_owned();
            }
        }
    }
    String::new()
}

// ---- known folders offered in Settings > Computer control ----

/// The id of a folder the user can name instead of its path ("Téléchargements/facture.pdf").
fn alias_id(first: &str) -> String {
    match first {
        "telechargements" | "downloads" => "downloads",
        "bureau" | "desktop" => "desktop",
        "images" | "pictures" | "photos" => "pictures",
        "captures" | "captures d ecran" | "screenshots" => "screenshots",
        "documents" | "docs" => "documents",
        _ => "",
    }
    .to_owned()
}

fn push_unique(out: &mut Vec<(String, PathBuf)>, id: &str, p: PathBuf) {
    if p.as_os_str().is_empty() {
        return;
    }
    let low = lower(&p.to_string_lossy());
    if out.iter().any(|(_, x)| lower(&x.to_string_lossy()) == low) {
        return;
    }
    out.push((id.to_owned(), p));
}

/// Known folders per system, offered (never ticked by default); missing ones are dropped.
pub fn known_folders(data_dir: &Path) -> Vec<(String, PathBuf)> {
    let home = home_dir().unwrap_or_default();
    let j = |parts: &[&str]| -> PathBuf {
        let mut p = home.clone();
        for x in parts {
            p.push(x);
        }
        p
    };
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    let mut pictures: Vec<PathBuf> = Vec::new();
    let mut xdg: HashMap<String, PathBuf> = HashMap::new();
    let one = if cfg!(windows) {
        std::env::var_os("OneDrive").map(PathBuf::from)
    } else {
        None
    };
    if cfg!(windows) {
        pictures.push(j(&["Pictures"]));
        if let Some(o) = &one {
            pictures.push(o.join("Pictures"));
        }
        push_unique(&mut out, "downloads", j(&["Downloads"]));
        push_unique(&mut out, "desktop", j(&["Desktop"]));
        if let Some(o) = &one {
            push_unique(&mut out, "desktop", o.join("Desktop"));
        }
    } else if cfg!(target_os = "macos") {
        pictures.push(j(&["Pictures"]));
        push_unique(&mut out, "downloads", j(&["Downloads"]));
        push_unique(&mut out, "desktop", j(&["Desktop"]));
    } else {
        let conf = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| j(&[".config"]))
            .join("user-dirs.dirs");
        if let Ok(txt) = std::fs::read_to_string(&conf) {
            let re =
                Regex::new(r#"^XDG_(DOWNLOAD|DESKTOP|PICTURES|DOCUMENTS)_DIR="([^"]+)""#).unwrap();
            for line in txt.lines() {
                if let Some(c) = re.captures(line) {
                    let key = c.get(1).unwrap().as_str().to_owned();
                    let raw = c.get(2).unwrap().as_str();
                    let val = match raw.strip_prefix("$HOME") {
                        Some(rest) => home.join(rest.trim_start_matches('/')),
                        None => PathBuf::from(raw),
                    };
                    xdg.insert(key, val);
                }
            }
        }
        pictures.push(
            xdg.get("PICTURES")
                .cloned()
                .unwrap_or_else(|| j(&["Pictures"])),
        );
        pictures.push(j(&["Images"]));
        push_unique(
            &mut out,
            "downloads",
            xdg.get("DOWNLOAD")
                .cloned()
                .unwrap_or_else(|| j(&["Downloads"])),
        );
        push_unique(&mut out, "downloads", j(&["Téléchargements"]));
        push_unique(
            &mut out,
            "desktop",
            xdg.get("DESKTOP")
                .cloned()
                .unwrap_or_else(|| j(&["Desktop"])),
        );
        push_unique(&mut out, "desktop", j(&["Bureau"]));
    }
    for p in &pictures {
        push_unique(&mut out, "screenshots", p.join("Screenshots"));
        push_unique(&mut out, "screenshots", p.join("Captures d'écran"));
        push_unique(&mut out, "screenshots", p.join("Captures"));
    }
    for p in &pictures {
        push_unique(&mut out, "pictures", p.clone());
    }
    if cfg!(windows) {
        push_unique(&mut out, "documents", j(&["Documents"]));
        if let Some(o) = &one {
            push_unique(&mut out, "documents", o.join("Documents"));
        }
    } else if cfg!(target_os = "macos") {
        push_unique(&mut out, "documents", j(&["Documents"]));
    } else {
        push_unique(
            &mut out,
            "documents",
            xdg.get("DOCUMENTS")
                .cloned()
                .unwrap_or_else(|| j(&["Documents"])),
        );
    }
    out.retain(|(_, p)| {
        std::fs::metadata(p).map(|m| m.is_dir()).unwrap_or(false)
            && root_problem(&p.to_string_lossy(), data_dir).is_empty()
    });
    out
}

// ---- reading a folder ----

/// One entry of a folder, after the hidden/protected/symlink filter.
#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub dir: bool,
    pub size: u64,
    pub mtime: SystemTime,
}

/// Entries of a folder that the tools may show: no hidden or protected name, no link.
pub fn entries(dir: &Path) -> Vec<Entry> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return out;
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || blocked_name(&name) {
            continue;
        }
        let full = dir.join(&name);
        let Ok(st) = std::fs::symlink_metadata(&full) else {
            continue;
        };
        let ft = st.file_type();
        if ft.is_symlink() || !(ft.is_file() || ft.is_dir()) {
            continue;
        }
        out.push(Entry {
            name,
            path: full,
            dir: ft.is_dir(),
            size: if ft.is_file() { st.len() } else { 0 },
            mtime: st.modified().unwrap_or(UNIX_EPOCH),
        });
    }
    out
}

/// The list of a folder, as the card shows it.
pub fn list(
    input: &str,
    roots: &[PathBuf],
    data_dir: &Path,
    base: Option<&Path>,
    blocked: &dyn Fn(&Path) -> String,
) -> Value {
    let c = match check_blocked(input, roots, data_dir, base, blocked) {
        Ok(c) => c,
        Err(e) => return json!({ "error": e }),
    };
    let Ok(st) = std::fs::metadata(&c.path) else {
        return json!({ "error": format!("Introuvable : {}", label(&c.path, &c.root)) });
    };
    if !st.is_dir() {
        return json!({ "error": format!("Ce n'est pas un dossier : {}", label(&c.path, &c.root)) });
    }
    let mut all: Vec<Entry> = entries(&c.path)
        .into_iter()
        .filter(|e| blocked(&e.path).is_empty())
        .collect();
    all.sort_by(|a, b| {
        b.dir
            .cmp(&a.dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    let shown: Vec<&Entry> = all.iter().take(MAX_LIST).collect();
    let mut lines: Vec<String> = shown
        .iter()
        .map(|e| {
            if e.dir {
                format!("[dossier] {} — {}", e.name, day_of(e.mtime))
            } else {
                format!(
                    "{} — {} — {} — {}",
                    e.name,
                    size_text(e.size),
                    day_of(e.mtime),
                    type_of(&e.name, false)
                )
            }
        })
        .collect();
    if all.len() > shown.len() {
        lines.push(format!("… et {} autres", all.len() - shown.len()));
    }
    let text = format!(
        "{} élément(s) dans {} :\n{}",
        all.len(),
        c.path.to_string_lossy(),
        if lines.is_empty() {
            "(vide)".to_owned()
        } else {
            lines.join("\n")
        }
    );
    let entries_json: Vec<Value> = shown
        .iter()
        .map(|e| {
            json!({
                "name": e.name,
                "dir": e.dir,
                "size": e.size,
                "date": iso_of(e.mtime),
            })
        })
        .collect();
    json!({
        "ok": true,
        "title": format!("Dossier {}", c.path.to_string_lossy()),
        "count": all.len(),
        "entries": entries_json,
        "text": text,
    })
}

/// "depuis": a number of days or a date (AAAA-MM-JJ, JJ/MM/AAAA). `None` means the date was not understood.
fn since(v: &str) -> Option<i64> {
    let s = clip(v, 20);
    if s.is_empty() {
        return Some(0);
    }
    let days = Regex::new(r"^\d{1,4}$").unwrap();
    if days.is_match(&s) {
        return Some(now_ms() - s.parse::<i64>().unwrap_or(0) * 86_400_000);
    }
    let iso = Regex::new(r"^(\d{4})-(\d{2})-(\d{2})$").unwrap();
    if let Some(c) = iso.captures(&s) {
        return local_midnight(&c);
    }
    let fr = Regex::new(r"^(\d{1,2})/(\d{1,2})/(\d{4})$").unwrap();
    if let Some(c) = fr.captures(&s) {
        return local_midnight(&c);
    }
    None
}

fn local_midnight(c: &regex::Captures) -> Option<i64> {
    let a: i32 = c.get(1)?.as_str().parse().ok()?;
    let b: u32 = c.get(2)?.as_str().parse().ok()?;
    let d: u32 = c.get(3)?.as_str().parse().ok()?;
    // the first group is the year for AAAA-MM-JJ, the day for JJ/MM/AAAA
    let (y, m, day) = if a > 31 {
        (a, b, d)
    } else {
        (d as i32, b, a as u32)
    };
    Local
        .with_ymd_and_hms(y, m, day, 0, 0, 0)
        .single()
        .map(|dt| dt.timestamp_millis())
}

fn escape_regex(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if ".+?^${}()|[]\\".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

struct SearchState<'a> {
    name: String,
    re: Option<Regex>,
    exts: Vec<String>,
    from: i64,
    blocked: &'a dyn Fn(&Path) -> String,
    data_dir: &'a Path,
    found: Vec<(Entry, PathBuf)>,
    visits: usize,
    cut: bool,
}

impl SearchState<'_> {
    fn walk(&mut self, dir: &Path, root: &Path, depth: usize) {
        for e in entries(dir) {
            self.visits += 1;
            if self.visits > MAX_VISITS {
                self.cut = true;
                return;
            }
            if !(self.blocked)(&e.path).is_empty() {
                continue;
            }
            let n = norm(&e.name);
            let ok_name = self.name.is_empty()
                || match &self.re {
                    Some(re) => re.is_match(&n),
                    None => n.contains(&self.name),
                };
            let ok_ext = self.exts.is_empty()
                || (!e.dir
                    && self
                        .exts
                        .contains(&ext_name(&e.name).trim_start_matches('.').to_lowercase()));
            let ok_date = self.from == 0 || ms_of(e.mtime) >= self.from;
            if ok_name && ok_ext && ok_date {
                self.found.push((e.clone(), root.to_path_buf()));
            }
            if e.dir && depth < MAX_DEPTH && !in_data(&e.path, self.data_dir) {
                self.walk(&e.path, root, depth + 1);
            }
            if self.cut {
                return;
            }
        }
    }
}

/// Search by name, extension, date or words of the content, from the allowed folders (or one given folder).
pub fn search(
    args: &Value,
    roots: &[PathBuf],
    data_dir: &Path,
    blocked: &dyn Fn(&Path) -> String,
) -> Value {
    let a = args.as_object().cloned().unwrap_or_default();
    let name = norm(&first_str(&a, &["nom", "name", "q"]));
    let ext_raw = first_str(&a, &["extension", "ext"]).to_lowercase();
    let exts: Vec<String> = Regex::new(r"[\s,;]+")
        .unwrap()
        .split(&ext_raw)
        .map(|e| {
            let e = e.strip_prefix('*').unwrap_or(e);
            e.strip_prefix('.').unwrap_or(e).to_owned()
        })
        .filter(|e| !e.is_empty())
        .take(10)
        .collect();
    let from = match since(&first_str(&a, &["depuis", "since"])) {
        Some(v) => v,
        None => {
            return json!({ "error": "Date non comprise : donne un nombre de jours ou une date AAAA-MM-JJ." })
        }
    };
    let content = first_str(&a, &["contenu", "content", "texte"]);
    let words = file_text::words(&content);
    if name.is_empty() && exts.is_empty() && from == 0 && words.is_empty() {
        return json!({ "error": "Dis ce qu'il faut chercher : un morceau du nom, une extension, une date ou des mots du contenu." });
    }
    let where_ = clip(&first_str(&a, &["dossier", "folder"]), 500);
    let starts: Vec<(PathBuf, PathBuf)> = if !where_.is_empty() {
        match check_blocked(&where_, roots, data_dir, None, blocked) {
            Ok(c) => vec![(c.path, c.root)],
            Err(e) => return json!({ "error": e }),
        }
    } else {
        live_roots(roots, data_dir)
            .into_iter()
            .map(|r| (r.clone(), r))
            .collect()
    };
    if starts.is_empty() {
        return json!({ "error": "Aucun dossier de fichiers autorisé : coche-en dans Réglages > Créateurs et plugins > Contrôle de l'ordinateur." });
    }
    let re = if name.contains('*') {
        let pattern = name
            .split('*')
            .map(escape_regex)
            .collect::<Vec<_>>()
            .join(".*");
        Regex::new(&format!("^{pattern}$")).ok()
    } else {
        None
    };
    let mut state = SearchState {
        name,
        re,
        exts,
        from,
        blocked,
        data_dir,
        found: Vec::new(),
        visits: 0,
        cut: false,
    };
    for (path, root) in &starts {
        if std::fs::metadata(path).map(|m| m.is_dir()).unwrap_or(false) {
            state.walk(path, root, 1);
        }
    }
    let mut found = state.found;
    found.sort_by_key(|(e, _)| std::cmp::Reverse(ms_of(e.mtime)));
    if !words.is_empty() {
        return search_inside(&found, &words, state.cut);
    }
    let shown: Vec<&(Entry, PathBuf)> = found.iter().take(MAX_RESULTS).collect();
    let mut lines: Vec<String> = shown
        .iter()
        .map(|(e, _)| {
            format!(
                "{}{} — {}",
                e.path.to_string_lossy(),
                if e.dir {
                    " [dossier]".to_owned()
                } else {
                    format!(" — {}", size_text(e.size))
                },
                day_of(e.mtime)
            )
        })
        .collect();
    if found.len() > shown.len() {
        lines.push(format!("… et {} autres", found.len() - shown.len()));
    }
    if state.cut {
        lines.push(format!(
            "(recherche arrêtée après {MAX_VISITS} éléments : précise le dossier)"
        ));
    }
    let text = format!(
        "{} résultat(s) :\n{}",
        found.len(),
        if lines.is_empty() {
            "(aucun)".to_owned()
        } else {
            lines.join("\n")
        }
    );
    json!({
        "ok": true,
        "title": "Recherche de fichiers",
        "count": found.len(),
        "text": text,
    })
}

/// The files, latest first, whose text holds every word, each with an excerpt.
fn search_inside(found: &[(Entry, PathBuf)], words: &[String], cut: bool) -> Value {
    let start = Instant::now();
    let mut lines: Vec<String> = Vec::new();
    let mut opened = 0;
    let mut stopped = "";
    let files = found
        .iter()
        .map(|(e, _)| e)
        .filter(|e| !e.dir && file_text::readable(&e.name));
    for e in files {
        if lines.len() >= MAX_CONTENT_RESULTS {
            stopped = "assez de résultats";
        } else if opened >= MAX_OPENED || start.elapsed() > MAX_SEARCH_TIME {
            stopped = "trop de fichiers à ouvrir";
        }
        if !stopped.is_empty() {
            break;
        }
        opened += 1;
        let excerpt = file_text::text_of(&e.path, MAX_TEXT_READ)
            .and_then(|t| file_text::excerpt(&t, words, EXCERPT));
        if let Some(x) = excerpt {
            lines.push(format!(
                "{} — {} — {}\n  « {x} »",
                e.path.to_string_lossy(),
                size_text(e.size),
                day_of(e.mtime)
            ));
        }
    }
    let count = lines.len();
    if lines.is_empty() {
        lines.push("(aucun)".to_owned());
    }
    if cut {
        stopped = "trop d'éléments";
    }
    if !stopped.is_empty() {
        lines.push(format!(
            "(recherche arrêtée, {stopped} : précise le dossier, le nom ou la date)"
        ));
    }
    json!({
        "ok": true,
        "title": "Recherche dans les fichiers",
        "count": count,
        "text": format!(
            "{count} fichier(s) avec ces mots, sur {opened} ouverts (textes, Word, Excel, PowerPoint et OpenDocument ; pas les PDF) :\n{}",
            lines.join("\n")
        ),
    })
}

/// Read the start of a small text file, or of the text of an office file.
pub fn read_small(
    input: &str,
    roots: &[PathBuf],
    data_dir: &Path,
    base: Option<&Path>,
    blocked: &dyn Fn(&Path) -> String,
) -> Value {
    let c = match check_blocked(input, roots, data_dir, base, blocked) {
        Ok(c) => c,
        Err(e) => return json!({ "error": e }),
    };
    let Ok(st) = std::fs::metadata(&c.path) else {
        return json!({ "error": format!("Introuvable : {}", label(&c.path, &c.root)) });
    };
    if !st.is_file() {
        return json!({ "error": format!("Ce n'est pas un fichier : {}", label(&c.path, &c.root)) });
    }
    let name = c
        .path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if file_text::is_office(&name) {
        let Some(text) = file_text::text_of(&c.path, 0) else {
            return json!({ "error": "Ce document ne contient pas de texte lisible." });
        };
        let mut out: String = text.trim().chars().take(MAX_READ).collect();
        if out.len() < text.trim().len() {
            out.push_str("\n… (début seulement)");
        }
        return json!({
            "ok": true,
            "title": format!("Fichier {}", c.path.to_string_lossy()),
            "text": out,
        });
    }
    if !TEXT_EXT.contains(&ext_name(&name).to_lowercase().as_str()) {
        return json!({ "error": "Nemos ne lit que les fichiers texte (txt, md, csv, json…), Word, Excel, PowerPoint et OpenDocument." });
    }
    let size = st.len();
    let take = std::cmp::min(size, MAX_READ as u64) as usize;
    let mut buf = vec![0u8; take];
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open(&c.path) else {
        return json!({ "error": format!("Introuvable : {}", label(&c.path, &c.root)) });
    };
    let n = f.read(&mut buf).unwrap_or(0);
    buf.truncate(n);
    if buf.contains(&0) {
        return json!({ "error": "Ce fichier n'est pas du texte." });
    }
    let text = String::from_utf8_lossy(&buf)
        .trim_end_matches('\u{FFFD}')
        .to_owned();
    let mut out = text;
    if size > MAX_READ as u64 {
        out.push_str(&format!(
            "\n… (début seulement : {} sur {})",
            size_text(MAX_READ as u64),
            size_text(size)
        ));
    }
    json!({
        "ok": true,
        "title": format!("Fichier {}", c.path.to_string_lossy()),
        "text": out,
    })
}

// ---- writing: the plan, then the run, then the undo ----

struct PlanCtx<'a> {
    roots: &'a [PathBuf],
    data_dir: &'a Path,
    base: Option<PathBuf>,
    blocked: &'a dyn Fn(&Path) -> String,
    created: HashSet<String>,
    moved: HashSet<String>,
    taken: HashSet<String>,
    ops: Vec<Value>,
}

impl PlanCtx<'_> {
    fn key(&self, p: &Path) -> String {
        lower(&lexical_abs(p).to_string_lossy())
    }

    fn exists(&self, p: &Path) -> bool {
        let k = self.key(p);
        self.taken.contains(&k)
            || self.created.contains(&k)
            || (p.exists() && !self.moved.contains(&k))
    }

    fn is_dir(&self, p: &Path) -> bool {
        let k = self.key(p);
        self.created.contains(&k) || (!self.moved.contains(&k) && p.is_dir())
    }

    fn unique(&self, dir: &Path, name: &str) -> PathBuf {
        let ext = ext_name(name);
        let stem = &name[..name.len() - ext.len()];
        let mut p = dir.join(name);
        let mut i = 2;
        while self.exists(&p) && i < 1000 {
            p = dir.join(format!("{stem} ({i}){ext}"));
            i += 1;
        }
        p
    }

    fn mkdir_chain(&mut self, dir: &Path, root: &Path) {
        let mut chain: Vec<PathBuf> = Vec::new();
        let mut d = dir.to_path_buf();
        loop {
            if self.exists(&d)
                || !inside(&d, root)
                || lower(&d.to_string_lossy()) == lower(&root.to_string_lossy())
            {
                break;
            }
            chain.insert(0, d.clone());
            match d.parent() {
                Some(parent) if parent != d => d = parent.to_path_buf(),
                _ => break,
            }
        }
        for d in chain {
            self.ops.push(json!({
                "kind": "mkdir",
                "from": "",
                "to": d.to_string_lossy(),
                "root": root.to_string_lossy(),
            }));
            let k = self.key(&d);
            self.created.insert(k);
        }
    }

    fn source(&self, v: &str, i: usize) -> Result<Checked, String> {
        let c = check_blocked(
            v,
            self.roots,
            self.data_dir,
            self.base.as_deref(),
            self.blocked,
        )
        .map_err(|e| format!("Étape {i} : {e}"))?;
        if lower(&c.path.to_string_lossy()) == lower(&c.root.to_string_lossy()) {
            return Err(format!(
                "Étape {i} : un dossier autorisé lui-même ne se déplace pas."
            ));
        }
        if !self.exists(&c.path) {
            return Err(format!(
                "Étape {i} : introuvable : {}",
                label(&c.path, &c.root)
            ));
        }
        let k = self.key(&c.path);
        if self.taken.contains(&k) || self.created.contains(&k) {
            return Err(format!(
                "Étape {i} : ce fichier vient d'être déplacé dans ce même plan."
            ));
        }
        for m in &self.moved {
            if inside(Path::new(&k), Path::new(m)) {
                return Err(format!(
                    "Étape {i} : son dossier a déjà été déplacé dans ce même plan."
                ));
            }
        }
        Ok(c)
    }
}

/// Validate the whole list against the disk and against itself (earlier steps of the same plan).
pub fn plan_ops(
    args: &Value,
    roots: &[PathBuf],
    data_dir: &Path,
    blocked: &dyn Fn(&Path) -> String,
) -> Value {
    let a = args.as_object().cloned().unwrap_or_default();
    let raw: Vec<Value> = if let Some(arr) = a.get("operations").and_then(Value::as_array) {
        arr.clone()
    } else if let Some(arr) = a.get("ops").and_then(Value::as_array) {
        arr.clone()
    } else if !first_str(&a, &["action"]).is_empty() {
        vec![args.clone()]
    } else {
        Vec::new()
    };
    if raw.is_empty() {
        return json!({ "error": "Aucune opération à faire." });
    }
    if raw.len() > MAX_OPS {
        return json!({ "error": format!("Trop d'opérations d'un coup ({MAX_OPS} au plus) : découpe le rangement.") });
    }
    let mut ctx = PlanCtx {
        roots,
        data_dir,
        base: None,
        blocked,
        created: HashSet::new(),
        moved: HashSet::new(),
        taken: HashSet::new(),
        ops: Vec::new(),
    };
    let dossier = first_str(&a, &["dossier"]);
    if !dossier.is_empty() {
        match check_blocked(&dossier, roots, data_dir, None, blocked) {
            Ok(c) => ctx.base = Some(c.path),
            Err(e) => return json!({ "error": e }),
        }
    }
    for (n, op) in raw.iter().enumerate() {
        let i = n + 1;
        let Some(op) = op.as_object() else {
            return json!({ "error": format!("Étape {i} invalide.") });
        };
        let Some(kind) = kind_of(&first_str(op, &["action", "op"])) else {
            return json!({ "error": format!("Étape {i} : action inconnue (renommer, deplacer, creer-dossier ou a-trier).") });
        };
        if kind == "mkdir" {
            let input = first_str(op, &["chemin", "dossier", "vers", "nom"]);
            let c = match check_blocked(&input, roots, data_dir, ctx.base.as_deref(), blocked) {
                Ok(c) => c,
                Err(e) => return json!({ "error": format!("Étape {i} : {e}") }),
            };
            if ctx.exists(&c.path) {
                if ctx.is_dir(&c.path) {
                    continue;
                }
                return json!({ "error": format!("Étape {i} : un fichier porte déjà ce nom.") });
            }
            ctx.mkdir_chain(&c.path, &c.root);
            continue;
        }
        let src_input = first_str(op, &["de", "from", "fichier", "source"]);
        let src = match ctx.source(&src_input, i) {
            Ok(c) => c,
            Err(e) => return json!({ "error": e }),
        };
        let mut name = src
            .path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut root = src.root.clone();
        let has_nom = !first_str(op, &["nom", "name"]).is_empty();
        let has_vers = !first_str(op, &["vers", "to"]).is_empty();
        let dest_dir: PathBuf;
        if kind == "rename" || (kind == "move" && has_nom && !has_vers) {
            let wanted = safe_name(&first_str(op, &["nom", "name", "vers"]));
            if wanted.is_empty() {
                return json!({ "error": format!("Étape {i} : nouveau nom vide ou refusé.") });
            }
            name =
                if !ext_name(&wanted).is_empty() || ext_name(&name).is_empty() || src.path.is_dir()
                {
                    wanted
                } else {
                    wanted + &ext_name(&name)
                };
            dest_dir = src.path.parent().map(Path::to_path_buf).unwrap_or_default();
        } else if kind == "move" {
            let vers = first_str(op, &["vers", "to", "dossier"]);
            let d = match check_blocked(&vers, roots, data_dir, ctx.base.as_deref(), blocked) {
                Ok(c) => c,
                Err(e) => return json!({ "error": format!("Étape {i} : {e}") }),
            };
            if ctx.exists(&d.path) && !ctx.is_dir(&d.path) {
                return json!({ "error": format!("Étape {i} : la destination n'est pas un dossier.") });
            }
            dest_dir = d.path.clone();
            root = d.root.clone();
            if has_nom {
                let w = safe_name(&first_str(op, &["nom", "name"]));
                if w.is_empty() {
                    return json!({ "error": format!("Étape {i} : nouveau nom vide ou refusé.") });
                }
                name = if !ext_name(&w).is_empty() || src.path.is_dir() {
                    w
                } else {
                    w + &ext_name(&name)
                };
            }
        } else {
            dest_dir = src.root.join(TRASH);
            if inside(&src.path, &dest_dir) {
                continue;
            }
        }
        if src.path.is_dir() && inside(&dest_dir, &src.path) {
            return json!({ "error": format!("Étape {i} : un dossier ne peut pas aller dans lui-même.") });
        }
        let mut to = dest_dir.join(&name);
        if lower(&to.to_string_lossy()) == lower(&src.path.to_string_lossy()) && to == src.path {
            continue;
        }
        let case_only = lower(&to.to_string_lossy()) == lower(&src.path.to_string_lossy())
            && same_file(&to, &src.path);
        if !case_only && ctx.exists(&to) {
            to = ctx.unique(&dest_dir, &name);
        }
        if let Err(e) = check_blocked(
            &to.to_string_lossy(),
            roots,
            data_dir,
            ctx.base.as_deref(),
            blocked,
        ) {
            return json!({ "error": format!("Étape {i} : {e}") });
        }
        ctx.mkdir_chain(&dest_dir, &root);
        ctx.ops.push(json!({
            "kind": "move",
            "from": src.path.to_string_lossy(),
            "to": to.to_string_lossy(),
            "root": src.root.to_string_lossy(),
        }));
        let k = ctx.key(&src.path);
        ctx.moved.insert(k);
        let k = ctx.key(&to);
        ctx.taken.insert(k);
    }
    if ctx.ops.is_empty() {
        return json!({ "error": "Rien à changer : tout est déjà en place." });
    }
    let mut roots_used: Vec<String> = Vec::new();
    for x in &ctx.ops {
        if let Some(r) = x.get("root").and_then(Value::as_str) {
            if !roots_used.iter().any(|y| y == r) {
                roots_used.push(r.to_owned());
            }
        }
    }
    let root = if roots_used.len() == 1 {
        roots_used[0].clone()
    } else {
        String::new()
    };
    json!({
        "ops": ctx.ops,
        "root": root,
        "summary": summarize(ctx.ops.as_slice(), "Ranger"),
    })
}

/// One line per step, "before → after", in plain paths so the card needs no translation for them.
fn summarize(ops: &[Value], verb: &str) -> String {
    let mut roots: Vec<String> = Vec::new();
    for x in ops {
        if let Some(r) = x.get("root").and_then(Value::as_str) {
            if !roots.iter().any(|y| y == r) {
                roots.push(r.to_owned());
            }
        }
    }
    let names: Vec<String> = roots
        .iter()
        .map(|r| {
            Path::new(r)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
        .collect();
    let mut lines = vec![format!(
        "{verb} dans {} ({} opération{}) :",
        names.join(", "),
        ops.len(),
        if ops.len() > 1 { "s" } else { "" }
    )];
    for (i, x) in ops.iter().take(40).enumerate() {
        let to = x.get("to").and_then(Value::as_str).unwrap_or("");
        let from = x.get("from").and_then(Value::as_str).unwrap_or("");
        let xroot = x.get("root").and_then(Value::as_str).unwrap_or("");
        let r = roots
            .iter()
            .find(|y| !to.is_empty() && inside(Path::new(to), Path::new(y)))
            .cloned()
            .unwrap_or_else(|| xroot.to_owned());
        let kind = x.get("kind").and_then(Value::as_str).unwrap_or("");
        let line = if kind == "mkdir" {
            format!("Nouveau dossier : {}", label(Path::new(to), Path::new(&r)))
        } else if kind == "rmdir" {
            format!(
                "Retirer le dossier vide : {}",
                label(Path::new(from), Path::new(&r))
            )
        } else {
            let fr = roots
                .iter()
                .find(|y| !from.is_empty() && inside(Path::new(from), Path::new(y)))
                .cloned()
                .unwrap_or_else(|| r.clone());
            format!(
                "{} → {}",
                label(Path::new(from), Path::new(&fr)),
                label(Path::new(to), Path::new(&r))
            )
        };
        lines.push(format!("{}. {}", i + 1, line));
    }
    if ops.len() > 40 {
        lines.push(format!("… et {} autres", ops.len() - 40));
    }
    lines.join("\n")
}

fn journal_path(data_dir: &Path) -> PathBuf {
    data_dir.join("fichiers-annulation.json")
}

fn read_journal(data_dir: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(journal_path(data_dir)).ok()?;
    let j: Value = serde_json::from_str(&text).ok()?;
    let ops = j.get("ops").and_then(Value::as_array)?;
    if ops.is_empty() {
        None
    } else {
        Some(j)
    }
}

fn write_journal(data_dir: &Path, ops: &[Value]) {
    let _ = std::fs::create_dir_all(data_dir);
    let path = journal_path(data_dir);
    if ops.is_empty() {
        let _ = std::fs::remove_file(&path);
        return;
    }
    let doc = json!({ "at": iso_of(SystemTime::now()), "ops": ops });
    let mut buf = Vec::new();
    let fmt = serde_json::ser::PrettyFormatter::with_indent(b" ");
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, fmt);
    use serde::Serialize;
    if doc.serialize(&mut ser).is_ok() {
        let _ = std::fs::write(&path, buf);
    }
}

fn fs_error(code: &str) -> String {
    match code {
        "EXDEV" => "Déplacement impossible entre deux disques différents.".to_owned(),
        "PROTECTED" => "Fichier protégé ou ouvert dans une autre appli.".to_owned(),
        "EEXIST" => "Le nom est déjà pris : rien n'a été écrasé.".to_owned(),
        _ => "L'opération a échoué.".to_owned(),
    }
}

fn classify(e: &std::io::Error) -> &'static str {
    let raw = e.raw_os_error();
    match raw {
        Some(18) => "EXDEV",                          // EXDEV
        Some(17) if cfg!(windows) => "EXDEV",         // ERROR_NOT_SAME_DEVICE
        Some(1) | Some(13) | Some(16) => "PROTECTED", // EPERM, EACCES, EBUSY
        Some(5) | Some(32) => "PROTECTED", // ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION
        Some(17) | Some(80) | Some(183) => "EEXIST",
        _ => "FAILED",
    }
}

/// Runs a plan built by `plan_ops` (rebuilt just before, at confirmation). The journal keeps every
/// step done, so a partial run can be undone too.
pub fn apply(
    planned: &Value,
    data_dir: &Path,
    stopped: &dyn Fn() -> bool,
    log: &dyn Fn(&str, &str),
) -> Value {
    let ops = planned
        .get("ops")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut done: Vec<Value> = Vec::new();
    let mut error = String::new();
    for (i, x) in ops.iter().enumerate() {
        if stopped() {
            error = "Arrêt d'urgence.".to_owned();
            break;
        }
        let kind = x.get("kind").and_then(Value::as_str).unwrap_or("");
        let from = PathBuf::from(x.get("from").and_then(Value::as_str).unwrap_or(""));
        let to = PathBuf::from(x.get("to").and_then(Value::as_str).unwrap_or(""));
        let target = if kind == "mkdir" {
            format!("creer {}", to.to_string_lossy())
        } else {
            format!("{} → {}", from.to_string_lossy(), to.to_string_lossy())
        };
        let outcome: Result<(), &'static str> = (|| {
            if kind == "mkdir" {
                if to.exists() {
                    if !to.is_dir() {
                        return Err("EEXIST");
                    }
                    return Ok(());
                }
                std::fs::create_dir(&to).map_err(|e| classify(&e))?;
            } else {
                let st = std::fs::symlink_metadata(&from).map_err(|e| classify(&e))?;
                if st.file_type().is_symlink() {
                    return Err("FAILED");
                }
                if to.exists()
                    && !(lower(&to.to_string_lossy()) == lower(&from.to_string_lossy())
                        && same_file(&to, &from))
                {
                    return Err("EEXIST");
                }
                std::fs::rename(&from, &to).map_err(|e| classify(&e))?;
            }
            Ok(())
        })();
        match outcome {
            Ok(()) => {
                done.push(json!({
                    "kind": kind,
                    "from": x.get("from").cloned().unwrap_or(Value::Null),
                    "to": x.get("to").cloned().unwrap_or(Value::Null),
                }));
                log(&target, "ok");
            }
            Err(code) => {
                let msg = fs_error(code);
                error = format!("Étape {} : {}", i + 1, msg);
                log(&target, &format!("échec : {msg}"));
                break;
            }
        }
    }
    if !done.is_empty() {
        write_journal(data_dir, &done);
    }
    let n = done
        .iter()
        .filter(|x| x.get("kind").and_then(Value::as_str) == Some("move"))
        .count();
    if !error.is_empty() {
        return json!({ "error": error, "undo": !done.is_empty() });
    }
    json!({
        "ok": true,
        "undo": true,
        "message": format!("Rangement fait : {n} fichier(s) renommé(s) ou déplacé(s). Tu peux l'annuler."),
    })
}

/// The reverse of the last run, checked like a new plan.
pub fn plan_undo(roots: &[PathBuf], data_dir: &Path, blocked: &dyn Fn(&Path) -> String) -> Value {
    let Some(j) = read_journal(data_dir) else {
        return json!({ "error": "Aucun rangement à annuler." });
    };
    let ops_in = j
        .get("ops")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut ops: Vec<Value> = Vec::new();
    for x in ops_in.iter().rev() {
        let kind = x.get("kind").and_then(Value::as_str).unwrap_or("");
        if kind == "mkdir" {
            let to = x.get("to").and_then(Value::as_str).unwrap_or("");
            match check_blocked(to, roots, data_dir, None, blocked) {
                Ok(c) => ops.push(json!({
                    "kind": "rmdir",
                    "from": to,
                    "to": "",
                    "root": c.root.to_string_lossy(),
                })),
                Err(e) => return json!({ "error": e }),
            }
        } else {
            let to = x.get("to").and_then(Value::as_str).unwrap_or("");
            let from = x.get("from").and_then(Value::as_str).unwrap_or("");
            let a = check_blocked(to, roots, data_dir, None, blocked);
            let b = check_blocked(from, roots, data_dir, None, blocked);
            match (a, b) {
                (Ok(_), Ok(bc)) => ops.push(json!({
                    "kind": "move",
                    "from": to,
                    "to": from,
                    "root": bc.root.to_string_lossy(),
                })),
                (Err(e), _) => return json!({ "error": e }),
                (_, Err(e)) => return json!({ "error": e }),
            }
        }
    }
    json!({
        "ops": ops,
        "at": j.get("at").cloned().unwrap_or(Value::Null),
        "summary": summarize(&ops, "Annuler le rangement"),
    })
}

/// Puts the last run back; never an overwrite (a taken name gets a " (2)" suffix).
pub fn undo(planned: &Value, data_dir: &Path, log: &dyn Fn(&str, &str)) -> Value {
    let ops = planned
        .get("ops")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut back = 0usize;
    let mut other = 0usize;
    for x in &ops {
        let kind = x.get("kind").and_then(Value::as_str).unwrap_or("");
        let from = PathBuf::from(x.get("from").and_then(Value::as_str).unwrap_or(""));
        if kind == "rmdir" {
            if from.exists()
                && std::fs::read_dir(&from)
                    .map(|mut d| d.next().is_none())
                    .unwrap_or(false)
            {
                let _ = std::fs::remove_dir(&from);
            }
            continue;
        }
        if !from.exists() {
            other += 1;
            continue;
        }
        let mut to = PathBuf::from(x.get("to").and_then(Value::as_str).unwrap_or(""));
        if to.exists() {
            let ext = ext_name(&to.to_string_lossy());
            let tos = to.to_string_lossy().into_owned();
            let stem = tos[..tos.len() - ext.len()].to_owned();
            let mut i = 2;
            while to.exists() && i < 1000 {
                to = PathBuf::from(format!("{stem} ({i}){ext}"));
                i += 1;
            }
            other += 1;
        }
        let moved = (|| {
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent).ok()?;
            }
            std::fs::rename(&from, &to).ok()
        })()
        .is_some();
        if moved {
            back += 1;
            log(
                &format!(
                    "annuler {} → {}",
                    from.to_string_lossy(),
                    to.to_string_lossy()
                ),
                "ok",
            );
        } else {
            other += 1;
            log(
                &format!("annuler {}", from.to_string_lossy()),
                "échec : L'opération a échoué.",
            );
        }
    }
    write_journal(data_dir, &[]);
    let tail = if other > 0 {
        format!(", {other} laissé(s) tel quel ou renommé(s) (nom déjà pris)")
    } else {
        String::new()
    };
    json!({
        "ok": true,
        "message": format!("Rangement annulé : {back} fichier(s) remis en place{tail}."),
    })
}

/// The last run still in the journal, for the "Annuler le rangement" button.
pub fn last_run(data_dir: &Path) -> Value {
    match read_journal(data_dir) {
        Some(j) => json!({
            "at": j.get("at").cloned().unwrap_or(Value::Null),
            "count": j.get("ops").and_then(Value::as_array).map(|a| a.len()).unwrap_or(0),
        }),
        None => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_root(name: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("nemos-localfiles-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn empty_data() -> PathBuf {
        std::env::temp_dir().join("nemos-localfiles-no-data")
    }

    #[test]
    fn refuses_network_and_odd_paths() {
        assert!(unsafe_input(""));
        assert!(unsafe_input("\\\\server\\share"));
        assert!(unsafe_input("//server/share"));
        assert!(unsafe_input("C:relative"));
        assert!(unsafe_input("a\u{0000}b"));
        assert!(!unsafe_input("C:\\Users\\moi"));
        assert!(!unsafe_input("/home/moi"));
    }

    #[test]
    fn refuses_a_whole_disk_and_the_home_folder() {
        let data = empty_data();
        let root = if cfg!(windows) { "C:\\" } else { "/" };
        assert_eq!(root_problem(root, &data), "racine");
        if let Some(home) = home_dir() {
            assert_eq!(root_problem(&home.to_string_lossy(), &data), "accueil");
        }
    }

    #[test]
    fn refuses_hidden_names_and_nemos_data() {
        let data = tmp_root("data");
        let inside = data.join("fichiers");
        std::fs::create_dir_all(&inside).unwrap();
        assert_eq!(root_problem(&inside.to_string_lossy(), &data), "nemos");
        let cache = tmp_root("cache").join(".cache");
        std::fs::create_dir_all(&cache).unwrap();
        assert_eq!(root_problem(&cache.to_string_lossy(), &data), "cache");
        let keys = tmp_root("keys");
        std::fs::write(keys.join("MES_CLES.txt"), "x").unwrap();
        assert!(is_blocked_name("MES_CLES.txt"));
        assert!(is_blocked_name(".bashrc"));
        assert!(!is_blocked_name("facture.pdf"));
    }

    #[test]
    fn cleans_and_keeps_only_the_good_roots() {
        let data = tmp_root("clean");
        let good = tmp_root("good");
        let list = vec![
            good.to_string_lossy().into_owned(),
            good.to_string_lossy().into_owned(),
            "/".to_owned(),
            data.to_string_lossy().into_owned(),
            "".to_owned(),
        ];
        let (roots, error) = clean_roots(&list, &data);
        assert_eq!(roots.len(), 1);
        assert_eq!(roots[0], good);
        assert!(!error.is_empty());
    }

    #[test]
    fn checks_a_path_inside_an_allowed_folder() {
        let data = tmp_root("check-data");
        let root = tmp_root("check-root");
        std::fs::create_dir_all(root.join("sous")).unwrap();
        std::fs::write(root.join("sous").join("note.txt"), "bonjour").unwrap();
        let roots = vec![root.clone()];

        let ok = check("note.txt", &roots, &data, Some(&root.join("sous"))).unwrap();
        assert_eq!(ok.path, root.join("sous").join("note.txt"));

        let abs = check(
            &root.join("sous").join("note.txt").to_string_lossy(),
            &roots,
            &data,
            None,
        )
        .unwrap();
        assert_eq!(abs.root, root);

        assert!(check("../secret", &roots, &data, None).is_err());
        assert!(check(".cache", &roots, &data, None).is_err());
        assert!(check("//server/share", &roots, &data, None).is_err());
        assert!(check("", &roots, &data, None).is_err());
        assert!(check("note.txt", &[], &data, None).is_err());
    }

    #[test]
    fn refuses_a_symlink_below_the_root() {
        #[cfg(unix)]
        {
            let data = tmp_root("link-data");
            let root = tmp_root("link-root");
            let outside = tmp_root("link-outside");
            std::fs::write(outside.join("secret.txt"), "x").unwrap();
            std::os::unix::fs::symlink(outside.join("secret.txt"), root.join("raccourci")).unwrap();
            let roots = vec![root.clone()];
            let err = check("raccourci", &roots, &data, None).unwrap_err();
            assert!(err.contains("Lien symbolique"), "{err}");
        }
    }

    #[test]
    fn labels_a_path_like_the_page_does() {
        let root = PathBuf::from("/tmp/Downloads");
        assert_eq!(
            label(&root.join("a").join("b.pdf"), &root),
            "Downloads/a/b.pdf"
        );
        assert_eq!(label(&root, &root), "Downloads");
    }

    fn fixture(name: &str) -> (PathBuf, PathBuf) {
        let root = tmp_root(&format!("act-{name}"));
        let data = tmp_root(&format!("act-{name}-data"));
        std::fs::create_dir_all(root.join("Sous")).unwrap();
        std::fs::create_dir_all(root.join("Vide")).unwrap();
        std::fs::write(root.join("a.txt"), "Bonjour le monde").unwrap();
        std::fs::write(root.join("b.csv"), "x,y\n1,2\n").unwrap();
        std::fs::write(root.join("Sous").join("note.md"), "# Note").unwrap();
        (root, data)
    }

    #[test]
    fn lists_a_folder_like_the_card() {
        let (root, data) = fixture("list");
        let roots = vec![root.clone()];
        let v = list(&root.to_string_lossy(), &roots, &data, None, &no_block);
        assert_eq!(v["ok"], true);
        assert_eq!(v["count"], 4);
        // folders first, then names
        assert_eq!(v["entries"][0]["name"], "Sous");
        assert_eq!(v["entries"][0]["dir"], true);
        let text = v["text"].as_str().unwrap();
        assert!(text.starts_with("4 élément(s) dans "), "{text}");
        assert!(text.contains("[dossier] Sous — "), "{text}");
        assert!(text.contains("a.txt — 16 o — "), "{text}");
        assert!(text.contains(" — txt"), "{text}");

        let file = list(
            &root.join("a.txt").to_string_lossy(),
            &roots,
            &data,
            None,
            &no_block,
        );
        assert!(file["error"]
            .as_str()
            .unwrap()
            .starts_with("Ce n'est pas un dossier : "));
    }

    #[test]
    fn reads_a_small_text_file_only() {
        let (root, data) = fixture("read");
        let roots = vec![root.clone()];
        let v = read_small("a.txt", &roots, &data, Some(&root), &no_block);
        assert_eq!(v["text"], "Bonjour le monde");
        let bin = root.join("bin.dat");
        std::fs::write(&bin, [0u8, 1, 2]).unwrap();
        let refused = read_small("bin.dat", &roots, &data, Some(&root), &no_block);
        assert!(refused["error"].as_str().unwrap().contains("texte"));
    }

    #[test]
    fn searches_by_name_extension_and_glob() {
        let (root, data) = fixture("search");
        let roots = vec![root.clone()];
        let ext = search(&json!({ "extension": "*.txt" }), &roots, &data, &no_block);
        assert_eq!(ext["count"], 1);
        assert!(ext["text"].as_str().unwrap().contains("a.txt"));
        let name = search(&json!({ "nom": "note" }), &roots, &data, &no_block);
        assert_eq!(name["count"], 1);
        let glob = search(&json!({ "nom": "*.md" }), &roots, &data, &no_block);
        assert_eq!(glob["count"], 1);
        let empty = search(&json!({}), &roots, &data, &no_block);
        assert!(empty["error"]
            .as_str()
            .unwrap()
            .starts_with("Dis ce qu'il faut chercher"));
        let bad = search(&json!({ "depuis": "nope" }), &roots, &data, &no_block);
        assert!(bad["error"]
            .as_str()
            .unwrap()
            .starts_with("Date non comprise"));
    }

    #[test]
    fn searches_inside_the_files() {
        let (root, data) = fixture("inside");
        std::fs::write(
            root.join("Sous").join("bail.txt"),
            "Le loyer passe à 800 euros",
        )
        .unwrap();
        std::fs::write(root.join("secret.txt"), "loyer").unwrap();
        let roots = vec![root.clone()];
        let blocked = |p: &Path| {
            if p.ends_with("secret.txt") {
                "non".to_owned()
            } else {
                String::new()
            }
        };
        let r = search(&json!({ "contenu": "LOYER 800" }), &roots, &data, &blocked);
        assert_eq!(r["count"], 1);
        assert!(r["text"].as_str().unwrap().contains("« Le loyer passe"));
        // the other criteria still narrow it, and a blocked file is never opened
        let one = search(
            &json!({ "contenu": "loyer", "nom": "secret" }),
            &roots,
            &data,
            &blocked,
        );
        assert_eq!(one["count"], 0);
        let ext = search(
            &json!({ "contenu": "loyer", "extension": "md" }),
            &roots,
            &data,
            &blocked,
        );
        assert_eq!(ext["count"], 0);
    }

    #[test]
    fn plans_applies_and_undoes_a_whole_run() {
        let (root, data) = fixture("plan");
        let roots = vec![root.clone()];
        let plan = plan_ops(
            &json!({ "operations": [
                { "action": "creer dossier", "nom": "Archive" },
                { "action": "deplacer", "de": "a.txt", "vers": "Archive" },
                { "action": "renommer", "de": "b.csv", "nom": "tableau" },
                { "action": "a-trier", "de": "Vide" },
            ] }),
            &roots,
            &data,
            &no_block,
        );
        let ops = plan["ops"].as_array().unwrap();
        assert_eq!(ops.len(), 5);
        assert_eq!(ops[0]["kind"], "mkdir");
        assert_eq!(
            ops[0]["to"].as_str().unwrap(),
            root.join("Archive").to_string_lossy()
        );
        assert_eq!(
            ops[2]["to"].as_str().unwrap(),
            root.join("tableau.csv").to_string_lossy()
        );
        assert!(plan["summary"]
            .as_str()
            .unwrap()
            .starts_with("Ranger dans "));

        let logs = std::sync::Mutex::new(Vec::<String>::new());
        let log = |t: &str, r: &str| logs.lock().unwrap().push(format!("{t} | {r}"));
        let applied = apply(&plan, &data, &|| false, &log);
        assert_eq!(applied["ok"], true);
        assert_eq!(
            applied["message"],
            "Rangement fait : 3 fichier(s) renommé(s) ou déplacé(s). Tu peux l'annuler."
        );
        assert!(root.join("Archive").join("a.txt").exists());
        assert!(root.join("tableau.csv").exists());
        assert!(root.join("_A trier").join("Vide").exists());
        assert_eq!(logs.lock().unwrap().len(), 5);

        let last = last_run(&data);
        assert_eq!(last["count"], 5);
        // one-space indent, like JSON.stringify(..., null, 1)
        let raw = std::fs::read_to_string(data.join("fichiers-annulation.json")).unwrap();
        assert!(raw.contains("\n \"ops\""), "{raw}");

        let back = plan_undo(&roots, &data, &no_block);
        assert!(back["summary"]
            .as_str()
            .unwrap()
            .starts_with("Annuler le rangement dans "));
        let undone = undo(&back, &data, &log);
        assert_eq!(
            undone["message"],
            "Rangement annulé : 3 fichier(s) remis en place."
        );
        assert!(root.join("a.txt").exists());
        assert!(root.join("b.csv").exists());
        assert!(!root.join("Archive").exists());
        assert!(!root.join("_A trier").exists());
        assert!(last_run(&data).is_null());
    }

    #[test]
    fn plan_refuses_bad_steps() {
        let (root, data) = fixture("plan-bad");
        let roots = vec![root.clone()];
        let none = plan_ops(&json!({}), &roots, &data, &no_block);
        assert_eq!(none["error"], "Aucune opération à faire.");
        let unknown = plan_ops(
            &json!({ "operations": [{ "action": "peindre" }] }),
            &roots,
            &data,
            &no_block,
        );
        assert!(unknown["error"]
            .as_str()
            .unwrap()
            .contains("action inconnue"));
        let missing = plan_ops(
            &json!({ "operations": [{ "action": "deplacer", "de": "absent.txt", "vers": "." }] }),
            &roots,
            &data,
            &no_block,
        );
        assert!(missing["error"].as_str().unwrap().contains("introuvable"));
        let same = plan_ops(
            &json!({ "operations": [{ "action": "renommer", "de": "a.txt", "nom": "a" }] }),
            &roots,
            &data,
            &no_block,
        );
        assert_eq!(same["error"], "Rien à changer : tout est déjà en place.");
    }

    #[test]
    fn makes_safe_names_and_understands_dates() {
        assert_eq!(safe_name("a/b"), "a b");
        assert_eq!(safe_name("con.txt"), "_con.txt");
        assert_eq!(safe_name(".."), "");
        assert_eq!(safe_name("  x  "), "x");
        assert_eq!(safe_name("a:b*c"), "a b c");
        assert_eq!(safe_name("MES_CLES.txt"), "");

        assert_eq!(since(""), Some(0));
        assert!(since("7").unwrap() > 0);
        assert!(since("2026-01-02").is_some());
        assert_eq!(since("02/01/2026"), since("2026-01-02"));
        assert_eq!(since("nope"), None);
    }

    #[test]
    fn recognises_action_verbs() {
        assert_eq!(kind_of("renommer"), Some("rename"));
        assert_eq!(kind_of("Créer dossier"), Some("mkdir"));
        assert_eq!(kind_of("a-trier"), Some("trash"));
        assert_eq!(kind_of("déplacer"), Some("move"));
        assert_eq!(kind_of("peindre"), None);
    }
}
