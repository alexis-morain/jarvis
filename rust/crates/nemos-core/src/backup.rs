// Back up and restore Nemos (#512): one .zip with the user's data, the keys and accesses only when asked.
// Only the names listed here are written or read back, so nothing else of the disk goes in or comes out.
// Left out: engines, caches, logs, the driven browser's profile, and the harnesses' folder (it holds their own sign-ins).
// Port of backup.js: same manifest, same entry names, same merge rules on restore.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Cursor, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Datelike, Local, SecondsFormat, Timelike};
use regex::Regex;
use serde::Serialize;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub const FORMAT: u32 = 1;
pub const MANIFEST: &str = "nemos-sauvegarde.json";
pub const FILES: [&str; 18] = [
    "reglages.json",
    "memoire.json",
    "dictionnaire.json",
    "casquettes.json",
    "agents.json",
    "connectors.json",
    "outils.json",
    "actions.json",
    "raccourcis.json",
    "modeles-synthese.json",
    "focus.json",
    "apprentissage.json",
    "statistiques.json",
    "notes-markdown.json",
    "frise-issues.json",
    "charte.json",
    "artefacts.json",
    "imports-autres-outils.json",
];
// mcp.json is an access: the addresses and arguments of the servers often carry a token
// telegram.json says whose phone may ask questions
pub const SECRET_FILES: [&str; 4] = ["MES_CLES.txt", "agenda.json", "mcp.json", "telegram.json"];
pub const FOLDERS: [&str; 4] = ["sessions", "reunions", "savoir-faire", "notes"];
pub const MAX_ENTRY: u64 = 1024 * 1024 * 1024;
pub const MAX_ZIP: u64 = 0xffff_fff0; // no zip64
pub const MAX_ENTRIES: usize = 60_000;
pub const KEEP_AUTO: usize = 3;
pub const DAMAGED: &str = "Ce fichier est abîmé ou n'est pas une sauvegarde de Nemos.";
const MAX_MANIFEST: u64 = 1_000_000;
const ZIP_TOO_BIG: &str = "Tes données sont trop grosses pour un seul fichier .zip (4 Go).";

/// A refusal shown to the page (`User`) or a technical failure that stays in the log.
#[derive(Debug)]
pub enum BackupError {
    User(String),
    Io(io::Error),
    Zip(String),
}

impl BackupError {
    pub fn user(message: impl Into<String>) -> Self {
        Self::User(message.into())
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::Zip(message.into())
    }

    pub fn is_user(&self) -> bool {
        matches!(self, Self::User(_))
    }

    /// Text the page may show: user refusals as they are, the rest hidden.
    pub fn public_message(&self) -> String {
        match self {
            Self::User(m) => m.clone(),
            _ => "La lecture du fichier a échoué. Réessaie.".to_owned(),
        }
    }

    pub fn detail(&self) -> String {
        match self {
            Self::User(m) => m.clone(),
            Self::Io(e) => e.to_string(),
            Self::Zip(m) => m.clone(),
        }
    }
}

impl std::fmt::Display for BackupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.detail())
    }
}

impl std::error::Error for BackupError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for BackupError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<zip::result::ZipError> for BackupError {
    fn from(e: zip::result::ZipError) -> Self {
        Self::Zip(e.to_string())
    }
}

/// The data folder and the folder of the meetings (it can be elsewhere).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Places {
    pub data: PathBuf,
    pub notes: PathBuf,
}

impl Places {
    pub fn new(data: impl Into<PathBuf>, notes: impl Into<PathBuf>) -> Self {
        Self {
            data: data.into(),
            notes: notes.into(),
        }
    }

    fn dir_of(&self, name: &str) -> PathBuf {
        if name == "reunions" {
            self.notes.clone()
        } else {
            self.data.join(name)
        }
    }
}

pub fn auto_dir(places: &Places) -> PathBuf {
    places.data.join("sauvegardes")
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    pub meetings: usize,
    pub sessions: usize,
    pub memories: usize,
    pub agents: usize,
    pub skills: usize,
    pub know_how: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub version: String,
    pub created_at: String,
    pub platform: String,
    pub keys: bool,
    pub counts: Counts,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreResult {
    pub version: String,
    pub created_at: String,
    pub platform: String,
    pub keys: bool,
    pub counts: Counts,
    /// Where the state before the restore was saved.
    pub saved: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    app: &'static str,
    format: u32,
    version: String,
    created_at: String,
    platform: &'static str,
    keys: bool,
    counts: Counts,
}

// ---- small helpers ----

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn regex<'a>(cell: &'a OnceLock<Regex>, pattern: &str) -> Option<&'a Regex> {
    if let Some(r) = cell.get() {
        return Some(r);
    }
    let r = Regex::new(pattern).ok()?;
    let _ = cell.set(r);
    cell.get()
}

pub fn platform() -> &'static str {
    match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        _ => "linux",
    }
}

fn pad2(n: u32) -> String {
    format!("{n:02}")
}

/// "2026-12-20-14h07", local time.
pub fn stamp(now: DateTime<Local>) -> String {
    format!(
        "{}-{}-{}-{}h{}",
        now.year(),
        pad2(now.month()),
        pad2(now.day()),
        pad2(now.hour()),
        pad2(now.minute())
    )
}

pub fn file_name(now: DateTime<Local>) -> String {
    format!("Nemos-sauvegarde-{}.zip", stamp(now))
}

fn parse_version(v: &str) -> Option<[u64; 3]> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = regex(&RE, r"^v?(\d{1,5})\.(\d{1,5})\.(\d{1,5})$")?;
    let caps = re.captures(v.trim())?;
    let mut out = [0u64; 3];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = caps.get(i + 1)?.as_str().parse().ok()?;
    }
    Some(out)
}

/// Is version a strictly above version b?
fn newer_than(a: &str, b: &str) -> bool {
    match (parse_version(a), parse_version(b)) {
        (Some(x), Some(y)) => x > y,
        _ => false,
    }
}

fn random_hex(bytes: usize) -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut hasher = Sha256::new();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    hasher.update(nanos.to_le_bytes());
    hasher.update(std::process::id().to_le_bytes());
    hasher.update(COUNTER.fetch_add(1, Ordering::Relaxed).to_le_bytes());
    let probe = Box::new(0u8);
    hasher.update((&*probe as *const u8 as usize).to_le_bytes());
    drop(probe);
    let digest = hasher.finalize();
    digest
        .iter()
        .take(bytes)
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn open_private(path: &Path) -> io::Result<File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = open_private(path)?;
    file.write_all(bytes)
}

fn clear_dir(dir: &Path) {
    let _ = fs::remove_dir_all(dir);
}

fn remove_recursive(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

fn cross_device(e: &io::Error) -> bool {
    #[cfg(unix)]
    return e.raw_os_error() == Some(18); // EXDEV
    #[cfg(windows)]
    return e.raw_os_error() == Some(17); // ERROR_NOT_SAME_DEVICE
    #[cfg(not(any(unix, windows)))]
    return false;
}

fn copy_recursive(from: &Path, to: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(from)?;
    if meta.is_dir() {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            copy_recursive(&entry.path(), &to.join(entry.file_name()))?;
        }
        Ok(())
    } else {
        fs::copy(from, to).map(|_| ())
    }
}

/// Renames, falling back to a copy when the two places are on different drives.
fn move_path(from: &Path, to: &Path) -> io::Result<()> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(e) if cross_device(&e) => {
            copy_recursive(from, to)?;
            remove_recursive(from)
        }
        Err(e) => Err(e),
    }
}

// ---- what goes in ----

fn segment_ok(segment: &str) -> bool {
    // Same rule as SEGMENT in backup.js, written without lookarounds.
    if segment.is_empty() {
        return false;
    }
    let chars: Vec<char> = segment.chars().collect();
    if chars.len() > 150 {
        return false;
    }
    if chars[0] == '.' {
        return false;
    }
    let last = chars[chars.len() - 1];
    if last == '.' || last == ' ' {
        return false;
    }
    if chars.iter().any(|c| {
        matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || (*c as u32) < 0x20
    }) {
        return false;
    }
    let lower = segment.to_ascii_lowercase();
    let stem = lower.split('.').next().unwrap_or("");
    if matches!(stem, "con" | "prn" | "aux" | "nul") {
        return false;
    }
    if stem.len() == 4
        && (stem.starts_with("com") || stem.starts_with("lpt"))
        && stem.as_bytes()[3].is_ascii_digit()
    {
        return false;
    }
    true
}

/// A name of the zip that Nemos writes back: a known file, or a file inside a known folder, never a path that leaves it.
pub fn allowed(name: &str) -> bool {
    if FILES.contains(&name) || SECRET_FILES.contains(&name) {
        return true;
    }
    let parts: Vec<&str> = name.split('/').collect();
    parts.len() > 1
        && parts.len() <= 8
        && FOLDERS.contains(&parts[0])
        && parts[1..].iter().all(|s| segment_ok(s))
}

struct Entry {
    name: String,
    file: PathBuf,
    needed: bool,
}

fn ls(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        if let Ok(name) = entry.file_name().into_string() {
            if segment_ok(&name) {
                out.push(name);
            }
        }
    }
    out.sort();
    out
}

fn walk(dir: &Path, prefix: &str, out: &mut Vec<Entry>, depth: usize) {
    if depth > 32 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_name) = entry.file_name().into_string() else {
            continue;
        };
        let name = format!("{prefix}/{file_name}");
        let full = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if segment_ok(&file_name) {
                walk(&full, &name, out, depth + 1);
            }
        } else if kind.is_file() && allowed(&name) {
            // links are never followed
            out.push(Entry {
                name,
                file: full,
                needed: false,
            });
        }
    }
}

fn collect(places: &Places, keys: bool) -> Vec<Entry> {
    let mut out = Vec::new();
    let mut names: Vec<&str> = FILES.to_vec();
    if keys {
        names.extend(SECRET_FILES.iter());
    }
    for name in names {
        let file = places.data.join(name);
        if file.exists() {
            out.push(Entry {
                name: name.to_owned(),
                file,
                needed: true,
            });
        }
    }
    for folder in FOLDERS {
        // the meetings' folder is chosen by the user and may hold anything: only the meetings themselves
        if folder == "reunions" {
            for id in ls(&places.notes) {
                let dir = places.notes.join(&id);
                if dir.join("reunion.json").exists() {
                    walk(&dir, &format!("reunions/{id}"), &mut out, 0);
                }
            }
        } else {
            walk(&places.dir_of(folder), folder, &mut out, 0);
        }
    }
    out
}

fn read_json(path: &Path) -> Option<Value> {
    let text = fs::read_to_string(path).ok()?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    serde_json::from_str(text).ok()
}

fn list_len(value: Option<&Value>, key: &str) -> usize {
    match value {
        Some(Value::Array(items)) => items.len(),
        Some(other) => other
            .get(key)
            .and_then(Value::as_array)
            .map(|items| items.len())
            .unwrap_or(0),
        None => 0,
    }
}

type JsonLookup<'a> = &'a dyn Fn(&str) -> Option<Value>;

fn count_of(names: &[String], json: JsonLookup<'_>) -> Counts {
    fn meetings() -> Option<&'static Regex> {
        static RE: OnceLock<Regex> = OnceLock::new();
        regex(&RE, r"^reunions/[^/]+/reunion\.json$")
    }
    fn sessions() -> Option<&'static Regex> {
        static RE: OnceLock<Regex> = OnceLock::new();
        regex(&RE, r"^sessions/[^/.]+\.json$")
    }
    fn know_how() -> Option<&'static Regex> {
        static RE: OnceLock<Regex> = OnceLock::new();
        regex(&RE, r"^savoir-faire/[^/]+/SKILL\.md$")
    }
    let count = |matcher: fn() -> Option<&'static Regex>| -> usize {
        names
            .iter()
            .filter(|name| matcher().is_some_and(|re| re.is_match(name)))
            .count()
    };
    Counts {
        meetings: count(meetings),
        sessions: count(sessions),
        memories: list_len(json("memoire.json").as_ref(), "memories"),
        agents: list_len(json("agents.json").as_ref(), "agents"),
        skills: list_len(json("casquettes.json").as_ref(), "items"),
        know_how: count(know_how),
    }
}

// ---- zip ----

fn zip_time(now: DateTime<Local>) -> zip::DateTime {
    zip::DateTime::from_date_and_time(
        now.year().clamp(1980, 2107) as u16,
        now.month() as u8,
        now.day() as u8,
        now.hour() as u8,
        now.minute() as u8,
        now.second() as u8,
    )
    .unwrap_or_default()
}

fn write_entry<W: Write + Seek>(
    zip: &mut ZipWriter<W>,
    name: &str,
    data: &[u8],
    time: zip::DateTime,
) -> Result<(), BackupError> {
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(time);
    zip.start_file(name, options)?;
    zip.write_all(data)?;
    Ok(())
}

/// Writes the archive; files are read one by one, so a long list of meetings never fills the memory.
pub fn create_archive<W: Write + Seek>(
    out: W,
    places: &Places,
    keys: bool,
    version: &str,
    now: DateTime<Local>,
) -> Result<(), BackupError> {
    let entries = collect(places, keys);
    let names: Vec<String> = entries.iter().map(|e| e.name.clone()).collect();
    let counts = count_of(&names, &|name| read_json(&places.data.join(name)));
    let manifest = Manifest {
        app: "nemos",
        format: FORMAT,
        version: version.to_owned(),
        created_at: now.to_utc().to_rfc3339_opts(SecondsFormat::Millis, true),
        platform: platform(),
        keys,
        counts,
    };
    let body = serde_json::to_vec_pretty(&manifest).map_err(io::Error::other)?;

    let mut zip = ZipWriter::new(out);
    let time = zip_time(now);
    write_entry(&mut zip, MANIFEST, &body, time)?;
    let mut total = body.len() as u64;
    for entry in &entries {
        let data = match fs::read(&entry.file) {
            Ok(data) => data,
            Err(_) if entry.needed => {
                return Err(BackupError::user(format!(
                    "Impossible de lire {}.",
                    entry.name
                )))
            }
            Err(_) => continue, // deleted meanwhile
        };
        if data.len() as u64 > MAX_ENTRY {
            return Err(BackupError::user(ZIP_TOO_BIG));
        }
        total += data.len() as u64;
        if total > MAX_ZIP {
            return Err(BackupError::user(ZIP_TOO_BIG));
        }
        write_entry(&mut zip, &entry.name, &data, time)?;
    }
    zip.finish()?;
    Ok(())
}

/// Creates the archive at `path` (parents created, file private on Unix); returns its size.
pub fn create_file(
    path: &Path,
    places: &Places,
    keys: bool,
    version: &str,
    now: DateTime<Local>,
) -> Result<u64, BackupError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    create_archive(open_private(path)?, places, keys, version, now)?;
    Ok(fs::metadata(path).map(|m| m.len()).unwrap_or(0))
}

fn read_entry<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    index: usize,
) -> Result<Vec<u8>, BackupError> {
    let mut file = zip
        .by_index(index)
        .map_err(|_| BackupError::user(DAMAGED))?;
    if file.size() > MAX_ENTRY || file.compressed_size() > MAX_ENTRY {
        return Err(BackupError::user(DAMAGED));
    }
    if !matches!(
        file.compression(),
        CompressionMethod::Stored | CompressionMethod::Deflated
    ) {
        return Err(BackupError::user(DAMAGED));
    }
    let expected = file.size();
    let mut data = Vec::new();
    file.read_to_end(&mut data)
        .map_err(|_| BackupError::user(DAMAGED))?;
    if data.len() as u64 != expected {
        return Err(BackupError::user(DAMAGED));
    }
    Ok(data)
}

fn js_number(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) => s.trim().parse::<f64>().ok(),
        Some(Value::Bool(true)) => Some(1.0),
        Some(Value::Bool(false)) => Some(0.0),
        Some(Value::Null) | None => None,
        _ => None,
    }
}

fn js_string_of(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(true)) => "true".to_owned(),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| match item {
                Value::Null => String::new(),
                other => js_string_of(Some(other)),
            })
            .collect::<Vec<_>>()
            .join(","),
        Some(Value::Object(_)) => "[object Object]".to_owned(),
        _ => String::new(),
    }
}

// Called once per allowed entry with its data; returning an error stops the whole read.
type EntryVisitor<'a> = &'a mut dyn FnMut(&str, &[u8]) -> Result<(), BackupError>;

/// Every entry is unpacked and checked here, before anything is asked: a damaged file is refused while nothing has changed.
fn read_archive<R: Read + Seek>(
    reader: R,
    version: &str,
    each: EntryVisitor<'_>,
) -> Result<BackupInfo, BackupError> {
    let mut zip = ZipArchive::new(reader).map_err(|_| BackupError::user(DAMAGED))?;
    if zip.len() > MAX_ENTRIES {
        return Err(BackupError::user(DAMAGED));
    }
    let mut manifest_index: Option<usize> = None;
    for i in 0..zip.len() {
        let is_manifest = match zip.by_index(i) {
            Ok(file) => file.name().is_ok_and(|n| n == MANIFEST),
            Err(_) => return Err(BackupError::user(DAMAGED)),
        };
        if is_manifest {
            manifest_index = Some(i);
            break;
        }
    }
    let Some(manifest_index) = manifest_index else {
        return Err(BackupError::user(DAMAGED));
    };
    let manifest_bytes = read_entry(&mut zip, manifest_index)?;
    if manifest_bytes.len() as u64 > MAX_MANIFEST {
        return Err(BackupError::user(DAMAGED));
    }
    let manifest: Value =
        serde_json::from_slice(&manifest_bytes).map_err(|_| BackupError::user(DAMAGED))?;
    if manifest.get("app").and_then(Value::as_str) != Some("nemos") {
        return Err(BackupError::user(DAMAGED));
    }
    let raw_version = js_string_of(manifest.get("version"));
    if parse_version(&raw_version).is_none() {
        return Err(BackupError::user(DAMAGED));
    }
    let format = js_number(manifest.get("format")).ok_or_else(|| BackupError::user(DAMAGED))?;
    if format > FORMAT as f64 {
        return Err(BackupError::user(DAMAGED));
    }
    if newer_than(&raw_version, version) {
        let shown: String = raw_version.chars().take(20).collect();
        return Err(BackupError::user(format!(
            "Cette sauvegarde vient d'une version plus récente de Nemos ({shown}). Mets d'abord Nemos à jour."
        )));
    }

    let mut names: Vec<String> = Vec::new();
    let mut json: HashMap<String, Value> = HashMap::new();
    for i in 0..zip.len() {
        if i == manifest_index {
            continue;
        }
        let name = zip
            .by_index(i)
            .and_then(|file| Ok(file.name()?.into_owned()))
            .map_err(|_| BackupError::user(DAMAGED))?;
        if !allowed(&name) {
            continue;
        }
        if !name.contains('/') && names.contains(&name) {
            continue;
        }
        let data = read_entry(&mut zip, i)?;
        if !name.contains('/') && name.ends_with(".json") {
            let parsed: Value =
                serde_json::from_slice(&data).map_err(|_| BackupError::user(DAMAGED))?;
            json.insert(name.clone(), parsed);
        }
        names.push(name.clone());
        each(&name, &data)?;
    }

    let created = manifest
        .get("createdAt")
        .and_then(Value::as_str)
        .unwrap_or("");
    let created_at = match DateTime::parse_from_rfc3339(created) {
        Ok(date) => date.to_utc().to_rfc3339_opts(SecondsFormat::Millis, true),
        Err(_) => String::new(),
    };
    let platform = match manifest.get("platform").and_then(Value::as_str) {
        Some(p) if ["win32", "darwin", "linux"].contains(&p) => p.to_owned(),
        _ => String::new(),
    };
    let keys = names
        .iter()
        .any(|name| SECRET_FILES.contains(&name.as_str()));
    let counts = count_of(&names, &|name| json.get(name).cloned());
    Ok(BackupInfo {
        version: raw_version.trim_start_matches('v').to_owned(),
        created_at,
        platform,
        keys,
        counts,
    })
}

/// Reads a backup file and returns what it holds, without touching the data.
pub fn inspect(path: &Path, version: &str) -> Result<BackupInfo, BackupError> {
    let file = File::open(path).map_err(|_| BackupError::user(DAMAGED))?;
    read_archive(file, version, &mut |_, _| Ok(()))
}

/// Same as `inspect`, from bytes already in memory (upload, test).
pub fn inspect_bytes(bytes: &[u8], version: &str) -> Result<BackupInfo, BackupError> {
    read_archive(Cursor::new(bytes), version, &mut |_, _| Ok(()))
}

/// Names the archive would restore, in the order they appear.
pub fn list_entries(path: &Path, version: &str) -> Result<(BackupInfo, Vec<String>), BackupError> {
    let file = File::open(path).map_err(|_| BackupError::user(DAMAGED))?;
    let mut names = Vec::new();
    let info = read_archive(file, version, &mut |name, _| {
        names.push(name.to_owned());
        Ok(())
    })?;
    Ok((info, names))
}

// ---- what comes back ----

fn js_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0).unwrap_or(true),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

fn truthy_or(value: Option<&Value>, default: Value) -> Value {
    match value {
        Some(v) if js_truthy(v) => v.clone(),
        _ => default,
    }
}

fn here(path: &str) -> bool {
    let path = Path::new(path);
    path.is_absolute() && path.exists()
}

fn here_value(value: Option<&Value>) -> bool {
    match value {
        Some(Value::String(s)) => here(s),
        _ => false,
    }
}

fn id_key(value: Option<&Value>) -> Option<String> {
    value.map(|v| v.to_string())
}

/// [...from, ...mine without the ids already there]
fn by_id(base: Vec<Value>, mine: Option<&Value>) -> Value {
    let ids: HashSet<Option<String>> = base.iter().map(|x| id_key(x.get("id"))).collect();
    let mut out = base;
    for item in mine.and_then(Value::as_array).into_iter().flatten() {
        if js_truthy(item) && !ids.contains(&id_key(item.get("id"))) {
            out.push(item.clone());
        }
    }
    Value::Array(out)
}

/// What describes a computer rather than its user stays the one of this computer: paths that do not exist here are dropped
/// (a backup can come from another system), and where the harnesses' folder is.
pub fn adapt(name: &str, data: Option<&Value>, mine: Option<&Value>) -> Value {
    let Some(d) = data else {
        return Value::Null;
    };
    let Some(object) = d.as_object() else {
        return d.clone();
    };
    let object = object.clone();
    let mine_object = mine.and_then(Value::as_object);
    let mine_get = |key: &str| mine_object.and_then(|m| m.get(key));
    let cards = |value: Option<&Value>| -> Vec<Value> {
        value
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter(|item| js_truthy(item) && here_value(item.get("path")))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    };

    if name == "reglages.json" {
        let mut out = object;
        for key in ["harnais", "localModel"] {
            out.remove(key);
            if let Some(value) = mine_get(key) {
                out.insert(key.to_owned(), value.clone());
            }
        }
        for key in ["codeFolders", "codeSessions"] {
            if js_truthy(&object_or(d, key)) || mine_get(key).is_some_and(js_truthy) {
                out.insert(key.to_owned(), by_id(cards(d.get(key)), mine_get(key)));
            }
        }
        let harnesses: Vec<Value> = d
            .get("codeHarnesses")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter(|item| {
                        js_truthy(item) && {
                            let command = js_string_of(item.get("command"));
                            !command.contains(['\\', '/']) || here(&command)
                        }
                    })
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        if d.get("codeHarnesses").is_some_and(js_truthy)
            || mine_get("codeHarnesses").is_some_and(js_truthy)
        {
            out.insert(
                "codeHarnesses".to_owned(),
                by_id(harnesses, mine_get("codeHarnesses")),
            );
        }
        if d.get("profileSource").and_then(Value::as_str) == Some("file")
            && !here_value(d.get("profileFile"))
        {
            out.insert(
                "profileFile".to_owned(),
                truthy_or(mine_get("profileFile"), Value::String(String::new())),
            );
            out.insert(
                "profileSource".to_owned(),
                truthy_or(mine_get("profileSource"), Value::String("text".to_owned())),
            );
        }
        return Value::Object(out);
    }

    if name == "actions.json" {
        let mut out = object;
        for key in ["folders", "fileFolders"] {
            if let Some(items) = d.get(key).and_then(Value::as_array) {
                let mut merged: Vec<Value> = Vec::new();
                let mut seen: HashSet<String> = HashSet::new();
                for item in items {
                    if here_value(Some(item)) && seen.insert(item.to_string()) {
                        merged.push(item.clone());
                    }
                }
                for item in mine_get(key)
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    if seen.insert(item.to_string()) {
                        merged.push(item.clone());
                    }
                }
                out.insert(key.to_owned(), Value::Array(merged));
            }
        }
        if let Some(apps) = d.get("apps").and_then(Value::as_array) {
            let kept: Vec<Value> = apps
                .iter()
                .filter(|app| {
                    js_truthy(app) && {
                        let exe = js_string_of(app.get("exe"));
                        here_value(app.get("exe")) || !exe.contains(['\\', '/'])
                    }
                })
                .cloned()
                .collect();
            let mut merged = kept.clone();
            for app in mine_get("apps")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if js_truthy(app) && !kept.iter().any(|x| x.get("name") == app.get("name")) {
                    merged.push(app.clone());
                }
            }
            out.insert("apps".to_owned(), Value::Array(merged));
        }
        return Value::Object(out);
    }

    // what is connected on this computer stays connected
    let key = match name {
        "connectors.json" => "connectors",
        "outils.json" => "tools",
        "mcp.json" => "servers",
        _ => return d.clone(),
    };
    let mut out: Map<String, Value> = mine_object.cloned().unwrap_or_default();
    for (k, v) in &object {
        out.insert(k.clone(), v.clone());
    }
    let base = object
        .get(key)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    out.insert(key.to_owned(), by_id(base, mine_get(key)));
    Value::Object(out)
}

fn object_or(value: &Value, key: &str) -> Value {
    value.get(key).cloned().unwrap_or(Value::Null)
}

/// The keys of the file win, those only this computer has stay.
pub fn merge_keys(text: &str, mine: &str) -> String {
    static NAME: OnceLock<Regex> = OnceLock::new();
    let re = regex(&NAME, r"^\s*([A-Za-z0-9_]+)\s*=");
    let name_of = |line: &str| -> Option<String> {
        re.and_then(|re| re.captures(line))
            .and_then(|caps| caps.get(1).map(|m| m.as_str().to_owned()))
    };
    let mut names: HashSet<String> = HashSet::new();
    for line in text.split('\n') {
        if let Some(name) = name_of(line.trim_end_matches('\r')) {
            names.insert(name);
        }
    }
    let extra: Vec<&str> = mine
        .split('\n')
        .map(|line| line.trim_end_matches('\r'))
        .filter(|line| name_of(line).is_some_and(|name| !names.contains(&name)))
        .collect();
    let mut out = text.trim_end().to_owned();
    out.push('\n');
    if !extra.is_empty() {
        out.push_str(&extra.join("\n"));
        out.push('\n');
    }
    out
}

fn is_auto_backup(name: &str) -> bool {
    name.starts_with("avant-restauration-") && name.ends_with(".zip")
}

#[allow(clippy::too_many_arguments)]
fn restore_steps(
    archive: &Path,
    places: &Places,
    version: &str,
    stage: &Path,
    aside: &Path,
    swapped: &mut Vec<(PathBuf, Option<PathBuf>)>,
    before_swap: &mut dyn FnMut() -> Result<(), BackupError>,
) -> Result<BackupInfo, BackupError> {
    let file = File::open(archive).map_err(|_| BackupError::user(DAMAGED))?;
    let mut units: Vec<(String, PathBuf)> = Vec::new();
    let mut seen: HashMap<String, usize> = HashMap::new();
    let info = read_archive(file, version, &mut |name, data| {
        let parts: Vec<&str> = name.split('/').collect();
        let (unit, destination) = if parts.len() == 1 {
            (name.to_owned(), places.data.join(name))
        } else {
            let unit = parts[..2].join("/");
            let destination = places.dir_of(parts[0]).join(parts[1]);
            (unit, destination)
        };
        if !seen.contains_key(&unit) {
            seen.insert(unit.clone(), units.len());
            units.push((unit, destination));
        }
        let mut target = stage.to_path_buf();
        for part in &parts {
            target.push(part);
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&target, data)?;
        Ok(())
    })?;

    before_swap()?;

    // From here on nothing is awaited: no other request can write between two swaps.
    for (unit, destination) in &units {
        let staged = stage.join(unit);
        if unit == "MES_CLES.txt" {
            let mine = fs::read_to_string(destination).unwrap_or_default();
            let mine = mine.strip_prefix('\u{feff}').unwrap_or(&mine).to_owned();
            let theirs = fs::read_to_string(&staged).unwrap_or_default();
            let theirs = theirs.strip_prefix('\u{feff}').unwrap_or(&theirs);
            write_private(&staged, merge_keys(theirs, &mine).as_bytes())?;
        } else if !unit.contains('/') {
            let fresh = read_json(&staged);
            let current = read_json(destination);
            let adapted = adapt(unit, fresh.as_ref(), current.as_ref());
            let text = serde_json::to_string_pretty(&adapted).map_err(io::Error::other)?;
            fs::write(&staged, text)?;
        }
    }

    for (unit, destination) in &units {
        let old = aside.join(unit);
        let had = destination.exists();
        if had {
            move_path(destination, &old)?;
        }
        swapped.push((destination.clone(), had.then(|| old.clone())));
        move_path(&stage.join(unit), destination)?;
    }
    clear_dir(stage);
    clear_dir(aside);

    // Keep only the latest automatic backups.
    let dir = auto_dir(places);
    let mut autos: Vec<String> = ls(&dir)
        .into_iter()
        .filter(|name| is_auto_backup(name))
        .collect();
    autos.sort();
    if autos.len() > KEEP_AUTO {
        for name in &autos[..autos.len() - KEEP_AUTO] {
            let _ = fs::remove_file(dir.join(name));
        }
    }
    Ok(info)
}

/// Restores a backup file over the data folder; the state before is saved in sauvegardes/ first.
/// `before_swap` is called just before the first change and may refuse (a meeting still recording).
pub fn restore(
    archive: &Path,
    places: &Places,
    version: &str,
    mut before_swap: impl FnMut() -> Result<(), BackupError>,
    now: DateTime<Local>,
) -> Result<RestoreResult, BackupError> {
    let dir = auto_dir(places);
    let stage = dir.join("en-cours");
    let aside = dir.join("remplace");
    fs::create_dir_all(&dir)?;
    clear_dir(&stage);
    clear_dir(&aside);
    let saved = dir.join(format!(
        "avant-restauration-{}-{}.zip",
        stamp(now),
        pad2(now.second())
    ));
    let saved_text = saved.to_string_lossy().into_owned();
    if let Err(error) = create_file(&saved, places, true, version, now) {
        let _ = fs::remove_file(&saved);
        return Err(if error.is_user() {
            error
        } else {
            BackupError::user("Impossible de sauvegarder l'état actuel : rien n'a été restauré.")
        });
    }

    let mut swapped: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
    match restore_steps(
        archive,
        places,
        version,
        &stage,
        &aside,
        &mut swapped,
        &mut before_swap,
    ) {
        Ok(info) => Ok(RestoreResult {
            version: info.version,
            created_at: info.created_at,
            platform: info.platform,
            keys: info.keys,
            counts: info.counts,
            saved: saved_text,
        }),
        Err(error) => {
            let mut whole = true;
            for (destination, old) in swapped.into_iter().rev() {
                let attempt = (|| -> io::Result<()> {
                    remove_recursive(&destination)?;
                    if let Some(old) = old {
                        move_path(&old, &destination)?;
                    }
                    Ok(())
                })();
                if attempt.is_err() {
                    whole = false;
                }
            }
            if whole {
                // otherwise what was set aside stays in sauvegardes/remplace
                clear_dir(&stage);
                clear_dir(&aside);
            }
            if error.is_user() {
                Err(error)
            } else {
                Err(BackupError::user(if whole {
                    "La restauration a échoué, rien n'a changé. Ferme ce qui utilise les fichiers de Nemos, puis réessaie.".to_owned()
                } else {
                    format!("La restauration s'est arrêtée en route. Ton état d'avant est dans {saved_text}.")
                }))
            }
        }
    }
}

// ---- routes ----

struct Pending {
    at: i64,
    keys: bool,
}

struct Upload {
    id: String,
    file: PathBuf,
}

/// State of the /api/backup routes: single-use download links, the uploaded file, one restore at a time.
pub struct Backup {
    places: Places,
    // the notes folder is read from the settings at each use, not kept from the start
    follow: bool,
    version: String,
    boot: String,
    downloads: Mutex<HashMap<String, Pending>>,
    upload: Mutex<Option<Upload>>,
    working: AtomicBool,
}

impl Backup {
    pub fn new(places: Places, version: impl Into<String>) -> Self {
        Self {
            places,
            follow: false,
            version: version.into(),
            boot: random_hex(6),
            downloads: Mutex::new(HashMap::new()),
            upload: Mutex::new(None),
            working: AtomicBool::new(false),
        }
    }

    /// The backup of the app: the notes folder is the one chosen in the settings. It can change
    /// while Nemos runs (Settings > Data), so it is read at each backup and each restore.
    pub fn for_data(data: impl Into<PathBuf>, version: impl Into<String>) -> Self {
        let data = data.into();
        let notes = crate::meetings::folder(&data).0;
        let mut backup = Self::new(Places::new(data, notes), version);
        backup.follow = true;
        backup
    }

    /// Token that changes at every start, so the page knows the engine restarted.
    pub fn boot(&self) -> &str {
        &self.boot
    }

    /// The data folder and the notes folder as they are now.
    pub fn places(&self) -> Places {
        if self.follow {
            Places::new(
                self.places.data.clone(),
                crate::meetings::folder(&self.places.data).0,
            )
        } else {
            self.places.clone()
        }
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    /// Where an uploaded archive is written while it is being checked.
    pub fn incoming(&self) -> PathBuf {
        auto_dir(&self.places).join("recue.zip")
    }

    pub fn forget(&self) {
        if let Ok(mut upload) = self.upload.lock() {
            *upload = None;
        }
        let _ = fs::remove_file(self.incoming());
    }

    /// A single-use download address, valid for a minute.
    pub fn prepare_download(&self, keys: bool) -> String {
        let id = random_hex(12);
        if let Ok(mut downloads) = self.downloads.lock() {
            let now = now_ms();
            downloads.retain(|_, pending| now - pending.at <= 60_000);
            downloads.insert(id.clone(), Pending { at: now, keys });
        }
        id
    }

    /// Returns whether the download includes the secrets, once.
    pub fn take_download(&self, id: &str) -> Option<bool> {
        let mut downloads = self.downloads.lock().ok()?;
        let pending = downloads.remove(id)?;
        if now_ms() - pending.at > 60_000 {
            return None;
        }
        Some(pending.keys)
    }

    pub fn is_working(&self) -> bool {
        self.working.load(Ordering::SeqCst)
    }

    pub fn begin_work(&self) -> Result<(), BackupError> {
        if self.working.swap(true, Ordering::SeqCst) {
            return Err(BackupError::user("Une restauration est déjà en cours."));
        }
        Ok(())
    }

    pub fn end_work(&self) {
        self.working.store(false, Ordering::SeqCst);
    }

    /// Writes an uploaded archive to disk, checks it, and remembers it until the restore.
    pub fn receive<R: Read>(&self, mut reader: R) -> Result<(String, BackupInfo), BackupError> {
        self.forget();
        let path = self.incoming();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = open_private(&path)?;
        let mut buffer = [0u8; 64 * 1024];
        let mut size: u64 = 0;
        loop {
            let read = reader.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            size += read as u64;
            if size > MAX_ZIP {
                return Err(BackupError::internal("too big"));
            }
            file.write_all(&buffer[..read])?;
        }
        drop(file);
        let info = inspect(&path, &self.version)?;
        let id = random_hex(12);
        if let Ok(mut upload) = self.upload.lock() {
            *upload = Some(Upload {
                id: id.clone(),
                file: path,
            });
        }
        Ok((id, info))
    }

    /// Restores the archive received by `receive`, once the page confirms its id.
    pub fn restore_upload(
        &self,
        id: &str,
        before_swap: impl FnMut() -> Result<(), BackupError>,
    ) -> Result<RestoreResult, BackupError> {
        let pending = self
            .upload
            .lock()
            .ok()
            .and_then(|upload| upload.as_ref().map(|u| (u.id.clone(), u.file.clone())));
        let Some((pending_id, file)) = pending else {
            return Err(BackupError::user(
                "Choisis de nouveau le fichier à restaurer.",
            ));
        };
        if pending_id != id {
            return Err(BackupError::user(
                "Choisis de nouveau le fichier à restaurer.",
            ));
        }
        let result = restore(
            &file,
            &self.places(),
            &self.version,
            before_swap,
            Local::now(),
        )?;
        self.forget();
        Ok(result)
    }

    /// Writes a backup of the current state to `path` (used by the download route).
    pub fn create_to(&self, path: &Path, keys: bool) -> Result<u64, BackupError> {
        create_file(path, &self.places(), keys, &self.version, Local::now())
    }

    pub fn download_name(&self) -> String {
        file_name(Local::now())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, text).unwrap();
    }

    struct Fixture {
        _dir: tempfile::TempDir,
        places: Places,
    }

    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let notes = dir.path().join("reunions-externes");
        fs::create_dir_all(&data).unwrap();
        fs::create_dir_all(&notes).unwrap();
        write(&data.join("reglages.json"), r#"{"harnais":"/tmp/x"}"#);
        write(
            &data.join("memoire.json"),
            r#"{"memories":[{"id":"a"},{"id":"b"}]}"#,
        );
        write(&data.join("sessions/s1.json"), r#"{"id":"s1"}"#);
        write(&data.join("savoir-faire/faire/SKILL.md"), "skill");
        write(&data.join("notes/n.txt"), "note");
        write(&notes.join("m1/reunion.json"), r#"{"id":"m1"}"#);
        write(&notes.join("m1/transcript.txt"), "texte");
        write(&notes.join("impots/secret.txt"), "jamais sauvegardé");
        write(&data.join("MES_CLES.txt"), "GEMINI_API_KEY=abc\n");
        write(
            &data.join("agenda.json"),
            r#"{"icalUrl":"https://x.test/SECRET"}"#,
        );
        write(&data.join("mcp.json"), r#"{"servers":[]}"#);
        Fixture {
            _dir: dir,
            places: Places::new(&data, &notes),
        }
    }

    fn archive(fixture: &Fixture, keys: bool) -> Vec<u8> {
        let mut buffer = Cursor::new(Vec::new());
        create_archive(&mut buffer, &fixture.places, keys, "1.59.0", Local::now()).unwrap();
        buffer.into_inner()
    }

    #[test]
    fn allows_only_known_names_and_their_folders() {
        assert!(allowed("reglages.json"));
        assert!(allowed("MES_CLES.txt"));
        assert!(allowed("sessions/s1.json"));
        assert!(allowed("reunions/m1/reunion.json"));
        assert!(allowed("notes/sous-dossier/note.txt"));
        assert!(!allowed("impots/secret.txt"));
        assert!(!allowed("sessions/../../secret.txt"));
        assert!(!allowed("sessions/.."));
        assert!(!allowed("/etc/passwd"));
        assert!(!allowed("sessions/a/b/c/d/e/f/g/h.json"));
        assert!(!allowed("sessions/CON.txt"));
        assert!(!allowed("sessions/lpt1"));
        assert!(!allowed("sessions/.cache"));
        assert!(!allowed("sessions/fin."));
        assert!(!allowed("sessions/fin "));
        assert!(!allowed("sessions/a\\b.json"));
        assert!(!allowed("nemos-sauvegarde.json"));
        assert!(segment_ok("RÉUNION 2026.json"));
    }

    #[test]
    fn writes_manifest_counts_and_skips_secrets_by_default() {
        let fixture = fixture();
        let bytes = archive(&fixture, false);
        let info = inspect_bytes(&bytes, "1.59.0").unwrap();
        assert_eq!(info.version, "1.59.0");
        assert_eq!(info.platform, platform());
        assert!(!info.keys);
        assert_eq!(info.counts.meetings, 1);
        assert_eq!(info.counts.sessions, 1);
        assert_eq!(info.counts.memories, 2);
        assert_eq!(info.counts.know_how, 1);
        assert!(!info.created_at.is_empty());
        let (_, names) = {
            let mut cursor = Cursor::new(bytes.clone());
            let mut names = Vec::new();
            let info = read_archive(&mut cursor, "1.59.0", &mut |name, _| {
                names.push(name.to_owned());
                Ok(())
            })
            .unwrap();
            (info, names)
        };
        assert!(names.contains(&"reglages.json".to_owned()));
        assert!(names.contains(&"reunions/m1/reunion.json".to_owned()));
        assert!(!names.iter().any(|n| n.contains("impots")));
        assert!(!names.iter().any(|n| n.starts_with("reunions-externes")));
        assert!(!names.contains(&"MES_CLES.txt".to_owned()));
        assert!(!names.contains(&"agenda.json".to_owned()));
    }

    #[test]
    fn keys_option_adds_the_secret_files() {
        let fixture = fixture();
        let bytes = archive(&fixture, true);
        let info = inspect_bytes(&bytes, "1.59.0").unwrap();
        assert!(info.keys);
    }

    #[test]
    fn refuses_a_damaged_or_foreign_file() {
        assert!(matches!(
            inspect_bytes(b"pas un zip", "1.59.0"),
            Err(BackupError::User(message)) if message == DAMAGED
        ));
        let fixture = fixture();
        let mut bytes = archive(&fixture, false);
        bytes.truncate(bytes.len() / 2);
        assert!(matches!(
            inspect_bytes(&bytes, "1.59.0"),
            Err(BackupError::User(message)) if message == DAMAGED
        ));
    }

    #[test]
    fn refuses_a_backup_from_a_newer_version() {
        let fixture = fixture();
        let bytes = archive(&fixture, false);
        match inspect_bytes(&bytes, "1.0.0") {
            Err(BackupError::User(message)) => {
                assert!(message.starts_with("Cette sauvegarde vient d'une version plus récente"));
                assert!(message.contains("1.59.0"));
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
        assert!(inspect_bytes(&bytes, "1.59.0").is_ok());
        assert!(inspect_bytes(&bytes, "2.0.0").is_ok());
    }

    #[test]
    fn merges_keys_keeping_local_only_ones() {
        let merged = merge_keys("A=1\nB=2\n", "A=0\nC=3\n");
        assert_eq!(merged, "A=1\nB=2\nC=3\n");
        assert_eq!(merge_keys("A=1", "A=0"), "A=1\n");
        assert_eq!(merge_keys("", "C=3"), "\nC=3\n");
    }

    #[test]
    fn adapt_keeps_this_computer_settings() {
        let dir = tempfile::tempdir().unwrap();
        let existing = dir.path().join("existe");
        fs::create_dir_all(&existing).unwrap();
        let data = serde_json::json!({
            "harnais": "/autre-machine",
            "localModel": "x",
            "codeFolders": [
                { "id": "garde", "path": existing.to_string_lossy() },
                { "id": "jette", "path": "/nulle-part/ici" }
            ],
            "profileSource": "file",
            "profileFile": "/nulle-part/profil.json",
            "chains": { "dialogue": [] }
        });
        let mine = serde_json::json!({
            "harnais": "/cette-machine",
            "profileSource": "text",
            "codeFolders": [{ "id": "local", "path": "/local" }]
        });
        let out = adapt("reglages.json", Some(&data), Some(&mine));
        assert_eq!(out["harnais"], "/cette-machine");
        assert!(out.get("localModel").is_none());
        let folders = out["codeFolders"].as_array().unwrap();
        assert_eq!(folders.len(), 2);
        assert_eq!(folders[0]["id"], "garde");
        assert_eq!(folders[1]["id"], "local");
        assert_eq!(out["profileSource"], "text");
        assert_eq!(out["profileFile"], "");
        assert!(out.get("chains").is_some());

        let out = adapt(
            "actions.json",
            Some(&serde_json::json!({"folders": ["/nulle-part", "/nulle-part/cache"]})),
            None,
        );
        assert_eq!(out["folders"], serde_json::json!([]));

        let out = adapt(
            "connectors.json",
            Some(&serde_json::json!({"connectors": [{"id": "a"}]})),
            Some(&serde_json::json!({"connectors": [{"id": "b"}]})),
        );
        assert_eq!(out["connectors"].as_array().unwrap().len(), 2);

        assert_eq!(adapt("memoire.json", None, None), Value::Null);
        assert_eq!(
            adapt("memoire.json", Some(&serde_json::json!("x")), None),
            serde_json::json!("x")
        );
    }

    #[test]
    fn restore_writes_files_and_keeps_the_previous_state() {
        let source = fixture();
        let bytes = archive(&source, true);
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let notes = dir.path().join("notes");
        fs::create_dir_all(&data).unwrap();
        fs::create_dir_all(&notes).unwrap();
        write(
            &data.join("memoire.json"),
            r#"{"memories":[{"id":"local"}]}"#,
        );
        write(
            &data.join("MES_CLES.txt"),
            "LOCAL_ONLY=1\nGEMINI_API_KEY=old\n",
        );
        let places = Places::new(&data, &notes);

        let archive_path = dir.path().join("sauvegarde.zip");
        fs::write(&archive_path, &bytes).unwrap();
        let result = restore(&archive_path, &places, "1.59.0", || Ok(()), Local::now()).unwrap();
        assert_eq!(result.version, "1.59.0");
        assert!(Path::new(&result.saved).exists());

        // data files are replaced, meetings go to the notes folder
        assert_eq!(
            fs::read_to_string(data.join("sessions/s1.json")).unwrap(),
            r#"{"id":"s1"}"#
        );
        assert_eq!(
            fs::read_to_string(notes.join("m1/reunion.json")).unwrap(),
            r#"{"id":"m1"}"#
        );
        // the keys of the backup win, the ones only here stay
        let keys = fs::read_to_string(data.join("MES_CLES.txt")).unwrap();
        assert!(keys.contains("GEMINI_API_KEY=abc"));
        assert!(keys.contains("LOCAL_ONLY=1"));
        // the secrets of the backup are restored
        assert!(fs::read_to_string(data.join("agenda.json"))
            .unwrap()
            .contains("SECRET"));
        // nothing left in the staging folders
        assert!(!auto_dir(&places).join("en-cours").exists());
        assert!(!auto_dir(&places).join("remplace").exists());
        // the local settings that describe this computer are kept
        let settings = fs::read_to_string(data.join("reglages.json")).unwrap();
        assert_eq!(settings.trim(), "{}");
    }

    #[test]
    fn restore_rolls_back_when_the_swap_is_refused() {
        let source = fixture();
        let bytes = archive(&source, false);
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        fs::create_dir_all(&data).unwrap();
        write(&data.join("memoire.json"), r#"{"memories":[]}"#);
        let places = Places::new(&data, dir.path().join("notes"));
        let archive_path = dir.path().join("sauvegarde.zip");
        fs::write(&archive_path, &bytes).unwrap();

        let error = restore(
            &archive_path,
            &places,
            "1.59.0",
            || Err(BackupError::user("Arrête d'abord l'enregistrement.")),
            Local::now(),
        )
        .unwrap_err();
        assert_eq!(error.public_message(), "Arrête d'abord l'enregistrement.");
        assert_eq!(
            fs::read_to_string(data.join("memoire.json")).unwrap(),
            r#"{"memories":[]}"#
        );
        assert!(!data.join("sessions").exists());
    }

    #[test]
    fn keeps_only_the_last_automatic_backups() {
        let source = fixture();
        let bytes = archive(&source, false);
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        fs::create_dir_all(&data).unwrap();
        let places = Places::new(&data, dir.path().join("notes"));
        let archive_path = dir.path().join("sauvegarde.zip");
        fs::write(&archive_path, &bytes).unwrap();
        let dir_auto = auto_dir(&places);
        fs::create_dir_all(&dir_auto).unwrap();
        for i in 0..(KEEP_AUTO + 2) {
            write(
                &dir_auto.join(format!(
                    "avant-restauration-2020-01-0{}-10h00-00.zip",
                    i + 1
                )),
                "vieux",
            );
        }
        let result = restore(&archive_path, &places, "1.59.0", || Ok(()), Local::now()).unwrap();
        let autos: Vec<String> = ls(&dir_auto)
            .into_iter()
            .filter(|name| is_auto_backup(name))
            .collect();
        assert_eq!(autos.len(), KEEP_AUTO);
        assert!(Path::new(&result.saved).exists());
    }

    #[test]
    fn the_app_backup_follows_the_notes_folder_chosen_meanwhile() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        write(&data.join("reglages.json"), "{}");
        write(
            &data.join("reunions/note-aaaaa/reunion.json"),
            r#"{"id":"note-aaaaa"}"#,
        );
        let backup = Backup::for_data(&data, "1.71.0");

        // Settings > Data: another folder, while Nemos runs
        let other = dir.path().join("ailleurs");
        write(
            &other.join("note-bbbbb/reunion.json"),
            r#"{"id":"note-bbbbb"}"#,
        );
        write(
            &other.join("note-ccccc/reunion.json"),
            r#"{"id":"note-ccccc"}"#,
        );
        write(
            &data.join("dossier-notes.json"),
            &serde_json::json!({ "dir": other }).to_string(),
        );
        let zip = dir.path().join("sauvegarde.zip");
        backup.create_to(&zip, false).unwrap();
        let info = inspect_bytes(&fs::read(&zip).unwrap(), "1.71.0").unwrap();
        assert_eq!(info.counts.meetings, 2);

        // and a restore puts the notes back in that folder, not in the one of the start
        fs::remove_dir_all(other.join("note-bbbbb")).unwrap();
        let (id, _) = backup
            .receive(Cursor::new(fs::read(&zip).unwrap()))
            .unwrap();
        backup.restore_upload(&id, || Ok(())).unwrap();
        assert!(other.join("note-bbbbb/reunion.json").is_file());
        assert!(!data.join("reunions/note-bbbbb").exists());
    }

    #[test]
    fn download_links_are_single_use() {
        let fixture = fixture();
        let backup = Backup::new(fixture.places.clone(), "1.59.0");
        assert_eq!(backup.boot().len(), 12);
        let id = backup.prepare_download(true);
        assert_eq!(id.len(), 24);
        assert_eq!(backup.take_download(&id), Some(true));
        assert_eq!(backup.take_download(&id), None);
        assert_eq!(backup.take_download("inconnu"), None);
    }

    #[test]
    fn received_upload_is_checked_then_forgotten() {
        let fixture = fixture();
        let bytes = archive(&fixture, false);
        let backup = Backup::new(fixture.places.clone(), "1.59.0");
        let (id, info) = backup.receive(Cursor::new(bytes.clone())).unwrap();
        assert_eq!(info.counts.sessions, 1);
        assert!(backup.incoming().exists());
        let result = backup.restore_upload(&id, || Ok(())).unwrap();
        assert!(Path::new(&result.saved).exists());
        assert!(!backup.incoming().exists());
        assert!(backup.restore_upload(&id, || Ok(())).is_err());
    }

    #[test]
    fn file_names_and_versions() {
        use chrono::TimeZone;
        // Built in local time so the expectation does not depend on the runner's timezone.
        let local = Local
            .with_ymd_and_hms(2026, 12, 5, 9, 7, 0)
            .single()
            .expect("2026-12-05 09:07 is unambiguous");
        assert_eq!(file_name(local), "Nemos-sauvegarde-2026-12-05-09h07.zip");
        assert!(newer_than("1.60.0", "1.59.0"));
        assert!(!newer_than("1.59.0", "1.59.0"));
        assert!(!newer_than("n'importe quoi", "1.59.0"));
        assert_eq!(parse_version("v1.2.3"), Some([1, 2, 3]));
        assert_eq!(parse_version("1.2"), None);
    }
}
