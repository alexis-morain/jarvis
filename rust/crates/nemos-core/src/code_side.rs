// The right bar of an App Code session (#567): the instructions the harness follows, its memory, the
// MCP servers configured for it and the files made since the session started. One rule for all of
// it: the page gives an item id, never a path; the list is computed again here and only what is in it
// is read or written. A format that could not be checked in the harness's documentation is "not
// available". A write keeps the version before it, and is refused if the file changed since its read.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, UNIX_EPOCH};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::frontmatter;
use crate::js::string;
use crate::mcp_import::parse_toml;

const MAX_TEXT: u64 = 400_000;
const MAX_CONFIG: u64 = 5_000_000;
const MAX_ITEMS: usize = 200;
const MAX_FILES: usize = 100;
const MAX_SEEN: usize = 20_000;
const MAX_SCAN: Duration = Duration::from_secs(2);
const MAX_BACKUPS: usize = 100;
static WRITING: Mutex<()> = Mutex::new(());
pub const MAX_IMAGE: u64 = 8_000_000;
pub const MAX_HTML: u64 = 2_000_000;

/// What the harness reads is never listed as a file the session made.
const HARNESS_FILES: [&str; 6] = [
    "claude.md",
    "claude.local.md",
    "agents.md",
    "agents.override.md",
    "gemini.md",
    "memory.md",
];

/// Extensions the system may open with its default app: documents, never something it would run.
const OPENABLE: [&str; 30] = [
    "html", "htm", "pdf", "txt", "md", "csv", "tsv", "json", "xml", "yaml", "yml", "log", "svg",
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "mp3", "wav", "ogg", "mp4", "webm", "docx", "xlsx",
    "pptx", "odt", "ods", "odp",
];

pub struct Ctx {
    /// claude, codex, opencode, vibe, agy; none for a free command.
    pub driver: Option<&'static str>,
    pub folder: PathBuf,
    pub env: HashMap<String, String>,
}

// ---- small helpers ----

pub fn item_id(key: &str) -> String {
    let digest = Sha256::digest(key.as_bytes());
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

fn id_of(path: &Path) -> String {
    item_id(&path.to_string_lossy())
}

fn read_text(f: &Path, max: u64) -> Option<String> {
    let meta = std::fs::metadata(f).ok()?;
    if !meta.is_file() || meta.len() > max {
        return None;
    }
    std::fs::read(f)
        .ok()
        .map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// A file whose real place (links followed) stays under one of the folders planned for it.
fn within(f: &Path, roots: &[&Path]) -> bool {
    let Ok(real) = std::fs::canonicalize(f) else {
        return false;
    };
    real.is_file()
        && roots
            .iter()
            .filter_map(|r| std::fs::canonicalize(r).ok())
            .any(|r| real.starts_with(r))
}

fn ms_of(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn excerpt(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && *l != "---" && !l.starts_with("<!--"))
        .take(4)
        .collect::<Vec<_>>()
        .join(" ");
    line.chars().take(220).collect()
}

fn has_frontmatter_key(text: &str, key: &str) -> bool {
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    if lines.next().map(str::trim_end) != Some("---") {
        return false;
    }
    lines
        .take_while(|l| l.trim_end() != "---")
        .any(|l| l.starts_with(key))
}

fn markdown_in(dir: &Path, deep: bool) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                // linked sub-folders are not walked: a link could lead back up
                if deep && e.file_type().is_ok_and(|t| t.is_dir()) && out.len() < MAX_ITEMS {
                    stack.push(p);
                }
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("md")) {
                out.push(p);
            }
        }
    }
    out.sort();
    out.truncate(MAX_ITEMS);
    out
}

/// The closest folder, from `start` up, that holds `.git`.
fn git_root(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .find(|d| d.join(".git").exists())
        .map(Path::to_path_buf)
}

/// The repository a worktree belongs to: all its worktrees share one memory.
fn main_repo(root: &Path) -> PathBuf {
    let Some(text) = read_text(&root.join(".git"), 4096) else {
        return root.to_path_buf();
    };
    let Some(dir) = text.trim().strip_prefix("gitdir:") else {
        return root.to_path_buf();
    };
    let dir = crate::app_code::absolutize(&root.join(dir.trim()).to_string_lossy());
    let parent = dir.parent();
    let git = parent.and_then(Path::parent);
    match (parent, git) {
        (Some(p), Some(g))
            if p.file_name().is_some_and(|n| n == "worktrees")
                && g.file_name().is_some_and(|n| n == ".git") =>
        {
            g.parent().unwrap_or(root).to_path_buf()
        }
        _ => root.to_path_buf(),
    }
}

/// Where an organisation puts the Claude Code instructions of every user: read, never written.
fn managed_dir() -> &'static Path {
    Path::new(if cfg!(windows) {
        "C:\\Program Files\\ClaudeCode"
    } else if cfg!(target_os = "macos") {
        "/Library/Application Support/ClaudeCode"
    } else {
        "/etc/claude-code"
    })
}

/// Why a change was not made.
#[derive(Debug, PartialEq)]
pub enum Refusal {
    Unknown,
    Changed,
    ReadOnly,
    TooLong,
    Failed,
}

impl Refusal {
    pub fn status(&self) -> u16 {
        match self {
            Refusal::Unknown => 404,
            Refusal::Changed => 409,
            Refusal::ReadOnly | Refusal::TooLong => 400,
            Refusal::Failed => 500,
        }
    }

    pub fn message(&self) -> &'static str {
        match self {
            Refusal::Unknown => "Élément introuvable : actualise la liste.",
            Refusal::Changed => {
                "Le fichier a changé depuis sa lecture : rien n'est écrit. Relis-le avant de le modifier."
            }
            Refusal::ReadOnly => "Ce fichier ne peut pas être modifié depuis Nemos.",
            Refusal::TooLong => "Texte trop long pour être enregistré.",
            Refusal::Failed => "Impossible d'écrire ce fichier.",
        }
    }
}

fn version_of(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Text Nemos can give back unchanged, in a file the system lets write.
fn editable(f: &Path, bytes: &[u8]) -> bool {
    !f.starts_with(managed_dir())
        && std::str::from_utf8(bytes).is_ok()
        && std::fs::metadata(f).is_ok_and(|m| !m.permissions().readonly())
}

/// The text as typed, with the line ends and the byte order mark the file had.
fn like_before(old: &str, new: &str) -> String {
    let mut out = new.replace("\r\n", "\n");
    if old.contains("\r\n") {
        out = out.replace('\n', "\r\n");
    }
    if old.starts_with('\u{feff}') && !out.starts_with('\u{feff}') {
        out.insert(0, '\u{feff}');
    }
    out
}

/// A copy of what is about to be replaced; the oldest copies go away.
fn keep_copy(backups: &Path, f: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::create_dir_all(backups)?;
    let name = f
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S%.3f");
    let copy = backups.join(format!("{stamp}-{}-{name}", id_of(f)));
    std::fs::write(&copy, bytes)?;
    // as closed to others as the original
    std::fs::set_permissions(&copy, std::fs::metadata(f)?.permissions())?;
    let mut all: Vec<PathBuf> = std::fs::read_dir(backups)?
        .flatten()
        .map(|e| e.path())
        .collect();
    all.sort();
    for old in all.iter().take(all.len().saturating_sub(MAX_BACKUPS)) {
        let _ = std::fs::remove_file(old);
    }
    Ok(())
}

/// Written beside, then renamed over: the harness never reads half a file. A linked file stays a link.
fn replace(f: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let real = std::fs::canonicalize(f)?;
    let temp = real.with_file_name(format!(".nemos-{}.tmp", crate::app_code::new_id()));
    let done = (|| -> std::io::Result<()> {
        let mut out = std::fs::File::options()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        out.write_all(bytes)?;
        out.set_permissions(std::fs::metadata(&real)?.permissions())?;
        out.sync_all()?;
        drop(out);
        std::fs::rename(&temp, &real)
    })();
    if done.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    done
}

/// The bytes of `f`, only if it is still what the page read.
fn unchanged(f: &Path, version: &str) -> Result<Vec<u8>, Refusal> {
    let bytes = std::fs::read(f).map_err(|_| Refusal::Changed)?;
    if version_of(&bytes) != version {
        return Err(Refusal::Changed);
    }
    Ok(bytes)
}

/// `~/.claude/projects/<name>`: every character that is not a letter or a digit becomes "-".
pub fn project_dir_name(path: &str) -> String {
    path.encode_utf16()
        .map(|u| match char::from_u32(u32::from(u)) {
            Some(c) if c.is_ascii_alphanumeric() => c,
            _ => '-',
        })
        .collect()
}

/// JSON with comments and trailing commas (opencode.jsonc).
fn strip_jsonc(src: &str) -> String {
    let chars: Vec<char> = src.trim_start_matches('\u{feff}').chars().collect();
    let mut out = String::new();
    let (mut i, mut quoted) = (0, false);
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if quoted {
            out.push(c);
            if c == '\\' {
                out.extend(next);
                i += 1;
            } else if c == '"' {
                quoted = false;
            }
        } else if c == '/' && next == Some('/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        } else if c == '/' && next == Some('*') {
            i += 2;
            while i < chars.len() && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                i += 1;
            }
            i += 2;
            continue;
        } else {
            if c == '}' || c == ']' {
                let kept = out.trim_end().len();
                if out[..kept].ends_with(',') {
                    out.truncate(kept - 1);
                }
            }
            quoted = c == '"';
            out.push(c);
        }
        i += 1;
    }
    out
}

impl Ctx {
    fn var(&self, name: &str) -> Option<&str> {
        self.env
            .get(name)
            .map(String::as_str)
            .filter(|v| !v.is_empty())
    }

    fn home(&self) -> PathBuf {
        PathBuf::from(
            self.var("HOME")
                .or_else(|| self.var("USERPROFILE"))
                .unwrap_or(""),
        )
    }

    /// A folder of the harness: its variable, else a folder of the home.
    fn dir(&self, var: &str, default: &str) -> PathBuf {
        match self.var(var) {
            Some(v) => PathBuf::from(v),
            None => self.home().join(default),
        }
    }

    fn claude_dir(&self) -> PathBuf {
        self.dir("CLAUDE_CONFIG_DIR", ".claude")
    }

    fn opencode_dir(&self) -> PathBuf {
        match self.var("OPENCODE_CONFIG_DIR") {
            Some(v) => PathBuf::from(v),
            None => match self.var("XDG_CONFIG_HOME") {
                Some(x) => PathBuf::from(x).join("opencode"),
                None => self.home().join(".config").join("opencode"),
            },
        }
    }

    /// The folder and its parents, closest first, up to `stop` included.
    fn up_to(&self, stop: Option<&Path>) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for d in self.folder.ancestors() {
            out.push(d.to_path_buf());
            if Some(d) == stop {
                break;
            }
        }
        out
    }

    /// The folders of the repository the session is in; just the folder outside a repository.
    fn repo_dirs(&self) -> Vec<PathBuf> {
        let root = git_root(&self.folder).unwrap_or_else(|| self.folder.clone());
        self.up_to(Some(&root))
    }

    /// A short, readable name of a file.
    fn shown(&self, f: &Path) -> String {
        let text = |p: &Path| p.to_string_lossy().replace('\\', "/");
        if let Ok(rel) = f.strip_prefix(&self.folder) {
            return text(rel);
        }
        match f.strip_prefix(self.home()) {
            Ok(rel) if !self.home().as_os_str().is_empty() => format!("~/{}", text(rel)),
            _ => text(f),
        }
    }

    // ---- instructions ----

    /// The instruction files of the harness, in the order it reads them. None: not known.
    pub fn instruction_files(&self) -> Option<Vec<PathBuf>> {
        let project = git_root(&self.folder).unwrap_or_else(|| self.folder.clone());
        let mut out: Vec<PathBuf> = Vec::new();
        let mut seen = HashSet::new();
        // `home`: the folder of the harness a user file belongs to, else the folder being walked
        let mut add = |f: PathBuf, place: &Path| -> bool {
            if !within(&f, &[place, &project]) {
                return false;
            }
            if seen.insert(f.clone()) {
                out.push(f);
            }
            true
        };
        let filled = |f: &Path| std::fs::metadata(f).is_ok_and(|m| m.is_file() && m.len() > 0);
        match self.driver? {
            "claude" => {
                let config = self.claude_dir();
                add(managed_dir().join("CLAUDE.md"), managed_dir());
                let user = config.join("CLAUDE.md");
                add(user.clone(), &config);
                for f in markdown_in(&config.join("rules"), true) {
                    if read_text(&f, MAX_TEXT).is_some_and(|t| !has_frontmatter_key(&t, "paths:")) {
                        add(f, &config);
                    }
                }
                // the filesystem root is skipped, as Claude Code does
                let mut dirs: Vec<PathBuf> = self.up_to(None);
                dirs.retain(|d| d.parent().is_some());
                dirs.reverse();
                let real_user = std::fs::canonicalize(&user).ok();
                let mine = ["CLAUDE.md", ".claude/CLAUDE.md", "CLAUDE.local.md"];
                // AGENTS.md is only read when no CLAUDE.md of the project stands on the way up
                let has_claude = dirs.iter().any(|d| {
                    mine.iter().any(|n| {
                        let f = d.join(n);
                        f.is_file() && std::fs::canonicalize(&f).ok() != real_user
                    })
                });
                for d in &dirs {
                    for n in mine {
                        add(d.join(n), d);
                    }
                    if !has_claude {
                        add(d.join("AGENTS.md"), d);
                        add(d.join(".claude").join("AGENTS.md"), d);
                    }
                    let rules = d.join(".claude").join("rules");
                    if rules != config.join("rules") {
                        for f in markdown_in(&rules, true) {
                            if read_text(&f, MAX_TEXT)
                                .is_some_and(|t| !has_frontmatter_key(&t, "paths:"))
                            {
                                add(f, d);
                            }
                        }
                    }
                }
            }
            "codex" => {
                let home = self.dir("CODEX_HOME", ".codex");
                for n in ["AGENTS.override.md", "AGENTS.md"] {
                    if filled(&home.join(n)) && add(home.join(n), &home) {
                        break;
                    }
                }
                let mut names = vec!["AGENTS.override.md".to_owned(), "AGENTS.md".to_owned()];
                let config = read_text(&home.join("config.toml"), MAX_CONFIG)
                    .and_then(|t| parse_toml(&t).ok())
                    .unwrap_or_default();
                for n in config["project_doc_fallback_filenames"]
                    .as_array()
                    .into_iter()
                    .flatten()
                {
                    let n = string(Some(n));
                    // a bare Markdown or text name: a path would leave the folder being walked
                    if !n.contains(['/', '\\']) && (n.ends_with(".md") || n.ends_with(".txt")) {
                        names.push(n);
                    }
                }
                for d in self.repo_dirs().iter().rev() {
                    for n in &names {
                        if filled(&d.join(n)) && add(d.join(n), d) {
                            break;
                        }
                    }
                }
            }
            "opencode" => {
                let off = |n: &str| self.var(n).is_some_and(|v| v != "0" && v != "false");
                let claude = !off("OPENCODE_DISABLE_CLAUDE_CODE")
                    && !off("OPENCODE_DISABLE_CLAUDE_CODE_PROMPT");
                let config = self.opencode_dir();
                if !add(config.join("AGENTS.md"), &config) && claude {
                    let dir = self.claude_dir();
                    add(dir.join("CLAUDE.md"), &dir);
                }
                if !off("OPENCODE_DISABLE_PROJECT_CONFIG") {
                    let home = self.home();
                    let dirs = if self.folder.starts_with(&home) && !home.as_os_str().is_empty() {
                        self.up_to(Some(&home))
                    } else {
                        self.repo_dirs()
                    };
                    for d in dirs.iter().rev() {
                        if !add(d.join("AGENTS.md"), d) && claude {
                            add(d.join("CLAUDE.md"), d);
                        }
                    }
                }
            }
            "vibe" => {
                let home = self.dir("VIBE_HOME", ".vibe");
                add(home.join("AGENTS.md"), &home);
                if let Some(root) = self.vibe_trust_root() {
                    for d in self.up_to(Some(&root)).iter().rev() {
                        add(d.join("AGENTS.md"), d);
                    }
                }
            }
            "agy" => {
                let gemini = self.home().join(".gemini");
                for d in [gemini.clone(), gemini.join("config")] {
                    add(d.join("AGENTS.md"), &gemini);
                    add(d.join("GEMINI.md"), &gemini);
                }
                for f in markdown_in(&gemini.join("config").join("rules"), false) {
                    add(f, &gemini);
                }
                for d in self.repo_dirs().iter().rev() {
                    for n in [
                        "AGENTS.md",
                        "GEMINI.md",
                        ".agents/AGENTS.md",
                        ".agents/GEMINI.md",
                    ] {
                        add(d.join(n), d);
                    }
                    for rules in [".agents/rules", ".agent/rules"] {
                        for f in markdown_in(&d.join(rules), false) {
                            add(f, d);
                        }
                    }
                }
            }
            _ => return None,
        }
        out.truncate(MAX_ITEMS);
        Some(out)
    }

    /// Vibe only reads a project whose closest decision in trusted_folders.toml is "trusted".
    fn vibe_trust_root(&self) -> Option<PathBuf> {
        let file = self.dir("VIBE_HOME", ".vibe").join("trusted_folders.toml");
        let decisions = parse_toml(&read_text(&file, MAX_CONFIG)?).ok()?;
        let listed = |key: &str, d: &Path| {
            let real = std::fs::canonicalize(d).ok();
            decisions[key]
                .as_array()
                .into_iter()
                .flatten()
                .any(|x| std::fs::canonicalize(string(Some(x))).ok() == real && real.is_some())
        };
        for d in self.folder.ancestors() {
            if listed("trusted", d) {
                return Some(d.to_path_buf());
            }
            if listed("untrusted", d) {
                return None;
            }
        }
        None
    }

    fn instructions(&self) -> Value {
        let Some(files) = self.instruction_files() else {
            return json!({ "available": false, "items": [] });
        };
        let items: Vec<Value> = files
            .iter()
            .map(|f| {
                let text = read_text(f, MAX_TEXT).unwrap_or_default();
                let body = frontmatter::parse(&text).1;
                json!({ "id": id_of(f), "title": self.shown(f), "excerpt": excerpt(&body) })
            })
            .collect();
        json!({ "available": true, "items": items })
    }

    // ---- memory: Claude Code only, the others have no documented files ----

    /// The memory folder of the project, or why there is none to show.
    pub fn memory_dir(&self) -> Result<PathBuf, &'static str> {
        if self.driver != Some("claude") {
            return Err("");
        }
        let config = self.claude_dir();
        let custom = |f: PathBuf| {
            read_text(&f, MAX_CONFIG)
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                .map(|v| string(v.get("autoMemoryDirectory")))
                .unwrap_or_default()
        };
        let root = git_root(&self.folder).unwrap_or_else(|| self.folder.clone());
        // a project's own settings could point anywhere on the computer: they are not followed
        for f in ["settings.json", "settings.local.json"] {
            let project = root.join(".claude").join(f);
            if project != config.join(f) && !custom(project).is_empty() {
                return Err(
                    "Ce projet range sa mémoire dans un dossier à lui : Nemos ne le lit pas.",
                );
            }
        }
        let own = custom(config.join("settings.json"));
        if !own.is_empty() {
            let dir = match own.strip_prefix("~/") {
                Some(rest) => self.home().join(rest),
                None => PathBuf::from(own),
            };
            return if dir.is_absolute() {
                Ok(dir)
            } else {
                Err("Le dossier de mémoire réglé dans Claude Code n'est pas un chemin complet.")
            };
        }
        let name = match self.var("CLAUDE_CODE_PROJECT_DIR_NAME") {
            Some(n) if self.var("CLAUDE_CONFIG_DIR").is_some() => project_dir_name(n),
            _ => project_dir_name(&main_repo(&root).to_string_lossy()),
        };
        Ok(config.join("projects").join(name).join("memory"))
    }

    /// The memory files: the index first, then the latest.
    pub fn memory_files(&self) -> Vec<PathBuf> {
        let Ok(dir) = self.memory_dir() else {
            return Vec::new();
        };
        let mut files: Vec<(bool, i64, PathBuf)> = markdown_in(&dir, false)
            .into_iter()
            .filter(|f| within(f, &[&dir]))
            .map(|f| {
                let at = std::fs::metadata(&f).map(|m| ms_of(&m)).unwrap_or(0);
                (f.file_name().is_some_and(|n| n == "MEMORY.md"), at, f)
            })
            .collect();
        files.sort_by_key(|f| std::cmp::Reverse((f.0, f.1)));
        files.into_iter().map(|(_, _, f)| f).collect()
    }

    fn memory(&self) -> Value {
        if let Err(why) = self.memory_dir() {
            return json!({ "available": !why.is_empty(), "note": why, "items": [] });
        }
        let items: Vec<Value> = self
            .memory_files()
            .iter()
            .map(|f| {
                let text = read_text(f, MAX_TEXT).unwrap_or_default();
                let (meta, body) = frontmatter::parse(&text);
                let file = f
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let mut title = string(meta.get("name"));
                if title.is_empty() {
                    title = file;
                }
                let mut about = string(meta.get("description"));
                if about.is_empty() {
                    about = excerpt(&body);
                }
                let at = std::fs::metadata(f).map(|m| ms_of(&m)).unwrap_or(0);
                json!({
                    "id": id_of(f),
                    "title": title.chars().take(120).collect::<String>(),
                    "excerpt": about.chars().take(220).collect::<String>(),
                    "at": at,
                })
            })
            .collect();
        json!({ "available": true, "items": items })
    }

    /// The full text of one item of `kind` ("instructions" or "memory"), only if it is in the list.
    pub fn file_of(&self, kind: &str, id: &str) -> Option<PathBuf> {
        let list = match kind {
            "instructions" => self.instruction_files()?,
            "memory" => self.memory_files(),
            _ => return None,
        };
        list.into_iter().find(|f| id_of(f) == id)
    }

    pub fn text(&self, kind: &str, id: &str) -> Option<Value> {
        let f = self.file_of(kind, id)?;
        if std::fs::metadata(&f).ok()?.len() > MAX_TEXT {
            return None;
        }
        let bytes = std::fs::read(&f).ok()?;
        let can = editable(&f, &bytes);
        // the index goes with its entries: it is edited, not deleted
        let index = f.file_name().is_some_and(|n| n == "MEMORY.md");
        Some(json!({
            "title": self.shown(&f),
            "text": String::from_utf8_lossy(&bytes),
            "version": version_of(&bytes),
            "editable": can,
            "deletable": can && kind == "memory" && !index,
        }))
    }

    /// Replaces the text of one item. The new version of the file.
    pub fn save(
        &self,
        kind: &str,
        id: &str,
        text: &str,
        version: &str,
        backups: &Path,
    ) -> Result<String, Refusal> {
        let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        let f = self.file_of(kind, id).ok_or(Refusal::Unknown)?;
        let old = unchanged(&f, version)?;
        if !editable(&f, &old) {
            return Err(Refusal::ReadOnly);
        }
        let new = like_before(&String::from_utf8_lossy(&old), text);
        if new.len() as u64 > MAX_TEXT {
            return Err(Refusal::TooLong);
        }
        keep_copy(backups, &f, &old).map_err(|_| Refusal::Failed)?;
        replace(&f, new.as_bytes()).map_err(|_| Refusal::Failed)?;
        Ok(version_of(new.as_bytes()))
    }

    /// Removes a memory entry and its line in the index.
    pub fn delete(&self, id: &str, version: &str, backups: &Path) -> Result<(), Refusal> {
        let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        let f = self.file_of("memory", id).ok_or(Refusal::Unknown)?;
        let old = unchanged(&f, version)?;
        let name = f
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if name == "MEMORY.md" || !editable(&f, &old) {
            return Err(Refusal::ReadOnly);
        }
        keep_copy(backups, &f, &old).map_err(|_| Refusal::Failed)?;
        std::fs::remove_file(&f).map_err(|_| Refusal::Failed)?;
        let index = self
            .memory_files()
            .into_iter()
            .find(|m| m.file_name().is_some_and(|n| n == "MEMORY.md"));
        let Some(index) = index else {
            return Ok(());
        };
        let Ok(text) = std::fs::read_to_string(&index) else {
            return Ok(());
        };
        let links = [format!("]({name})"), format!("](./{name})")];
        let kept: String = text
            .split_inclusive('\n')
            .filter(|line| !links.iter().any(|l| line.contains(l.as_str())))
            .collect();
        if kept != text && editable(&index, text.as_bytes()) {
            keep_copy(backups, &index, text.as_bytes()).map_err(|_| Refusal::Failed)?;
            replace(&index, kept.as_bytes()).map_err(|_| Refusal::Failed)?;
        }
        Ok(())
    }

    // ---- connectors: names and kinds only, never a command, an address or a value ----

    fn connectors(&self) -> Value {
        let Some(driver) = self.driver else {
            return json!({ "available": false, "items": [] });
        };
        let mut list = Servers::default();
        match driver {
            "claude" => self.claude_servers(&mut list),
            "codex" => {
                let home = self.dir("CODEX_HOME", ".codex");
                list.toml_table(&self.shown_file(home.join("config.toml")), "user");
                for d in self.repo_dirs().iter().rev() {
                    let f = d.join(".codex").join("config.toml");
                    if f != home.join("config.toml") {
                        list.toml_table(&self.shown_file(f), "project");
                    }
                }
            }
            "opencode" => {
                let global = self.opencode_dir();
                for n in ["opencode.json", "opencode.jsonc"] {
                    list.opencode(&self.shown_file(global.join(n)), "user");
                }
                for d in self.up_to(None).iter().rev() {
                    for n in [
                        "opencode.json",
                        "opencode.jsonc",
                        ".opencode/opencode.json",
                        ".opencode/opencode.jsonc",
                    ] {
                        if *d != global {
                            list.opencode(&self.shown_file(d.join(n)), "project");
                        }
                    }
                }
            }
            "vibe" => {
                let home = self.dir("VIBE_HOME", ".vibe");
                list.toml_array(&self.shown_file(home.join("config.toml")), "user");
                if self.vibe_trust_root().is_some() {
                    let near = self
                        .up_to(Some(&self.home()))
                        .into_iter()
                        .map(|d| d.join(".vibe").join("config.toml"))
                        .find(|f| f.is_file());
                    if let Some(f) = near.filter(|f| *f != home.join("config.toml")) {
                        list.toml_array(&self.shown_file(f), "project");
                    }
                }
            }
            "agy" => {
                let global = self.home().join(".gemini").join("config");
                list.json_servers(&self.shown_file(global.join("mcp_config.json")), "user");
                for d in self.repo_dirs().iter().rev() {
                    let f = d.join(".agents").join("mcp_config.json");
                    list.json_servers(&self.shown_file(f), "project");
                }
            }
            _ => return json!({ "available": false, "items": [] }),
        }
        list.done()
    }

    fn shown_file(&self, f: PathBuf) -> (PathBuf, String) {
        let name = self.shown(&f);
        (f, name)
    }

    fn claude_servers(&self, list: &mut Servers) {
        let user_file = match self.var("CLAUDE_CONFIG_DIR") {
            Some(d) => PathBuf::from(d).join(".claude.json"),
            None => self.home().join(".claude.json"),
        };
        let user = self.shown_file(user_file);
        let config = list.read_json(&user);
        let repo = git_root(&self.folder).unwrap_or_else(|| self.folder.clone());
        let keys = [self.folder.clone(), repo.clone(), main_repo(&repo)];
        let slashed = |p: &str| p.replace('\\', "/");
        let project = config["projects"].as_object().and_then(|all| {
            keys.iter().find_map(|k| {
                let k = slashed(&k.to_string_lossy());
                all.iter().find(|(p, _)| slashed(p) == k).map(|(_, v)| v)
            })
        });
        let project = project.cloned().unwrap_or_default();
        // later scopes win over earlier ones of the same name: user, then project, then local
        list.add_all(&config["mcpServers"], "user");
        for d in self.repo_dirs().iter().rev() {
            list.json_servers(&self.shown_file(d.join(".mcp.json")), "project");
        }
        list.add_all(&project["mcpServers"], "local");
        let mut off: HashSet<(String, bool)> = HashSet::new();
        for n in project["disabledMcpServers"]
            .as_array()
            .into_iter()
            .flatten()
        {
            off.insert((string(Some(n)), false));
        }
        let settings = [
            self.claude_dir().join("settings.json"),
            repo.join(".claude").join("settings.json"),
            repo.join(".claude").join("settings.local.json"),
        ];
        let rejected = settings
            .iter()
            .filter_map(|f| read_text(f, MAX_CONFIG))
            .filter_map(|t| serde_json::from_str::<Value>(&t).ok())
            .chain([project.clone()]);
        for v in rejected {
            for n in v["disabledMcpjsonServers"].as_array().into_iter().flatten() {
                off.insert((string(Some(n)), true));
            }
        }
        for s in &mut list.items {
            let from_file = s["scope"] == "project";
            if off.contains(&(string(s.get("name")), from_file)) {
                s["disabled"] = json!(true);
            }
        }
    }

    // ---- the files made since the session started ----

    /// `untracked`: what git says is new, relative to the folder; none outside a repository.
    pub fn new_files(&self, since: i64, untracked: Option<Vec<String>>) -> (Vec<NewFile>, bool) {
        let started = Instant::now();
        let mut out = Vec::new();
        let (mut seen, mut cut) = (0usize, false);
        let over = |seen: usize| seen > MAX_SEEN || started.elapsed() > MAX_SCAN;
        let mut take = |rel: &str| {
            let hidden = rel
                .split('/')
                .any(|p| p.starts_with('.') || p == "node_modules" || p == "..");
            let name = rel.rsplit('/').next().unwrap_or("").to_lowercase();
            if hidden || HARNESS_FILES.contains(&name.as_str()) {
                return;
            }
            // component by component: Windows' own programs do not take "/"
            let path = rel.split('/').fold(self.folder.clone(), |p, c| p.join(c));
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                return;
            };
            let at = ms_of(&meta);
            if meta.is_file() && at >= since && within(&path, &[&self.folder]) {
                out.push(NewFile {
                    rel: rel.to_owned(),
                    path,
                    size: meta.len(),
                    at,
                });
            }
        };
        match untracked {
            Some(list) => {
                for rel in list {
                    seen += 1;
                    if over(seen) {
                        cut = true;
                        break;
                    }
                    take(&rel);
                }
            }
            None => {
                let mut stack = vec![String::new()];
                'walk: while let Some(dir) = stack.pop() {
                    let Ok(rd) = std::fs::read_dir(self.folder.join(&dir)) else {
                        continue;
                    };
                    for e in rd.flatten() {
                        seen += 1;
                        if over(seen) {
                            cut = true;
                            break 'walk;
                        }
                        let name = e.file_name().to_string_lossy().into_owned();
                        if name.starts_with('.') || name == "node_modules" {
                            continue;
                        }
                        let rel = if dir.is_empty() {
                            name
                        } else {
                            format!("{dir}/{name}")
                        };
                        match e.file_type() {
                            Ok(t) if t.is_dir() => stack.push(rel),
                            Ok(t) if t.is_file() => take(&rel),
                            _ => {}
                        }
                    }
                }
            }
        }
        out.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.rel.cmp(&b.rel)));
        cut |= out.len() > MAX_FILES;
        out.truncate(MAX_FILES);
        (out, cut)
    }

    /// One of the files listed, by its id.
    pub fn new_file(
        &self,
        since: i64,
        untracked: Option<Vec<String>>,
        id: &str,
    ) -> Option<NewFile> {
        if since <= 0 {
            return None;
        }
        let (files, _) = self.new_files(since, untracked);
        files.into_iter().find(|f| item_id(&f.rel) == id)
    }

    /// Everything the bar shows. `since`: when the session started, 0 when not known.
    pub fn overview(&self, since: i64, untracked: Option<Vec<String>>) -> Value {
        let (files, truncated) = if since > 0 {
            self.new_files(since, untracked)
        } else {
            (Vec::new(), false)
        };
        let files: Vec<Value> = files
            .iter()
            .map(|f| {
                json!({
                    "id": item_id(&f.rel), "title": f.rel, "at": f.at, "size": f.size,
                    "kind": kind_of(&f.rel), "openable": openable(&f.rel),
                })
            })
            .collect();
        json!({
            "instructions": self.instructions(),
            "memory": self.memory(),
            "connectors": self.connectors(),
            "files": { "available": since > 0, "items": files, "truncated": truncated },
        })
    }
}

pub struct NewFile {
    pub rel: String,
    pub path: PathBuf,
    pub size: u64,
    pub at: i64,
}

fn extension(name: &str) -> String {
    Path::new(name)
        .extension()
        .map(|x| x.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

pub fn kind_of(name: &str) -> &'static str {
    match extension(name).as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" => "image",
        "html" | "htm" => "html",
        _ => "file",
    }
}

pub fn openable(name: &str) -> bool {
    OPENABLE.contains(&extension(name).as_str())
}

pub fn image_type(name: &str) -> &'static str {
    match extension(name).as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        _ => "text/plain; charset=utf-8",
    }
}

/// What the bar shows of a file: an image, or the source of an HTML page (sent as plain text, so it
/// is never a page of Nemos's own origin).
pub fn preview(f: &NewFile) -> Option<(&'static str, Vec<u8>)> {
    let max = match kind_of(&f.rel) {
        "image" => MAX_IMAGE,
        "html" => MAX_HTML,
        _ => return None,
    };
    if f.size > max {
        return None;
    }
    Some((image_type(&f.rel), std::fs::read(&f.path).ok()?))
}

/// Opens a document with its default app. Anything else (a program, a script…) is only shown in its
/// folder: the file was written by the harness, a click must not run it.
pub fn open(f: &NewFile) -> bool {
    let (cmd, args) = open_command(&f.path, openable(&f.rel), std::env::consts::OS);
    std::process::Command::new(cmd)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .is_ok()
}

pub(crate) fn open_command(
    path: &Path,
    openable: bool,
    os: &str,
) -> (&'static str, Vec<std::ffi::OsString>) {
    let parent = path.parent().unwrap_or(path);
    let target = if openable { path } else { parent };
    match os {
        "windows" => ("explorer.exe", vec![target.into()]),
        "macos" if openable => ("open", vec![path.into()]),
        "macos" => ("open", vec!["-R".into(), path.into()]),
        _ => ("xdg-open", vec![target.into()]),
    }
}

/// The files git does not track nor ignore under the folder; none when it is not a repository.
pub async fn untracked(folder: &Path) -> Option<Vec<String>> {
    let run = crate::local_engine::quiet("git")
        .arg("-C")
        .arg(folder)
        // a repository's own configuration must not get a program run by reading it
        .args(["-c", "core.fsmonitor=false"])
        .args(["ls-files", "--others", "--exclude-standard", "-z"])
        .env("GIT_TERMINAL_PROMPT", "0")
        .kill_on_drop(true)
        .output();
    match tokio::time::timeout(Duration::from_secs(5), run).await {
        Ok(Ok(o)) if o.status.success() => Some(
            String::from_utf8_lossy(&o.stdout)
                .split('\0')
                .filter(|x| !x.is_empty())
                .map(str::to_owned)
                .collect(),
        ),
        _ => None,
    }
}

// ---- MCP servers ----

#[derive(Default)]
struct Servers {
    items: Vec<Value>,
    errors: Vec<String>,
}

impl Servers {
    /// One server: its name, a known kind, where it comes from. Nothing else leaves the file.
    fn add(&mut self, name: &str, e: &Value, scope: &str) {
        let name: String = name.chars().filter(|c| !c.is_control()).take(80).collect();
        if name.is_empty() || !e.is_object() {
            return;
        }
        let declared = string(e.get("transport").or_else(|| e.get("type"))).to_lowercase();
        let kind = match declared.as_str() {
            "stdio" | "local" => "stdio",
            "sse" => "sse",
            "ws" => "ws",
            "http" | "streamable-http" | "remote" => "http",
            _ if ["url", "serverUrl"].iter().any(|k| e.get(k).is_some()) => "http",
            _ => "stdio",
        };
        let disabled = e.get("disabled") == Some(&Value::Bool(true))
            || e.get("enabled") == Some(&Value::Bool(false));
        self.items.retain(|x| x["name"] != name.as_str());
        if self.items.len() < MAX_ITEMS {
            self.items
                .push(json!({ "name": name, "type": kind, "scope": scope, "disabled": disabled }));
        }
    }

    fn add_all(&mut self, map: &Value, scope: &str) {
        for (name, e) in map.as_object().into_iter().flatten() {
            self.add(name, e, scope);
        }
    }

    fn read(&mut self, file: &(PathBuf, String), parse: fn(&str) -> Option<Value>) -> Value {
        if !file.0.is_file() {
            return Value::Null;
        }
        match read_text(&file.0, MAX_CONFIG).and_then(|t| parse(&t)) {
            Some(v) => v,
            None => {
                self.errors.push(file.1.clone());
                Value::Null
            }
        }
    }

    fn read_json(&mut self, file: &(PathBuf, String)) -> Value {
        self.read(file, |t| serde_json::from_str(&strip_jsonc(t)).ok())
    }

    fn json_servers(&mut self, file: &(PathBuf, String), scope: &str) {
        let v = self.read_json(file);
        self.add_all(&v["mcpServers"], scope);
    }

    fn opencode(&mut self, file: &(PathBuf, String), scope: &str) {
        let v = self.read_json(file);
        // "mcp": { name: {…} } or, in newer versions, "mcp": { "servers": { name: {…} } }
        let nested = &v["mcp"]["servers"];
        if nested.is_object() && nested.get("type").is_none() {
            self.add_all(nested, scope);
        } else {
            self.add_all(&v["mcp"], scope);
        }
    }

    fn toml_table(&mut self, file: &(PathBuf, String), scope: &str) {
        let v = self.read(file, |t| parse_toml(t).ok());
        self.add_all(&v["mcp_servers"], scope);
    }

    fn toml_array(&mut self, file: &(PathBuf, String), scope: &str) {
        let v = self.read(file, |t| parse_toml(t).ok());
        for e in v["mcp_servers"].as_array().into_iter().flatten() {
            self.add(&string(e.get("name")), e, scope);
        }
    }

    fn done(self) -> Value {
        json!({ "available": true, "items": self.items, "unreadable": self.errors })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Map;

    fn write(f: &Path, text: &str) {
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, text).unwrap();
    }

    /// A home and a repository, both in a temporary folder.
    fn setup(driver: &'static str) -> (tempfile::TempDir, Ctx) {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let repo = home.join("my_repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(repo.join("sub")).unwrap();
        let env = HashMap::from([("HOME".to_owned(), home.to_string_lossy().into_owned())]);
        let ctx = Ctx {
            driver: Some(driver),
            folder: repo.join("sub"),
            env,
        };
        (tmp, ctx)
    }

    fn titles(v: &Value) -> Vec<String> {
        v["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| string(x.get("title").or_else(|| x.get("name"))))
            .collect()
    }

    #[test]
    fn instructions_follow_each_harness() {
        let (_tmp, mut ctx) = setup("claude");
        let (home, repo) = (ctx.home(), ctx.folder.parent().unwrap().to_path_buf());
        write(&home.join(".claude/CLAUDE.md"), "user");
        write(&repo.join("AGENTS.md"), "agents");
        // no CLAUDE.md in the project: the AGENTS.md counts
        let got = titles(&ctx.instructions());
        assert!(got.contains(&"~/.claude/CLAUDE.md".to_owned()));
        assert!(got.contains(&"~/my_repo/AGENTS.md".to_owned()));
        write(&repo.join("CLAUDE.md"), "claude");
        write(&ctx.folder.join("CLAUDE.local.md"), "mine");
        write(&repo.join(".claude/rules/a.md"), "rule");
        write(
            &repo.join(".claude/rules/b.md"),
            "---\npaths:\n - x\n---\nrule",
        );
        let got = titles(&ctx.instructions());
        assert!(got.contains(&"CLAUDE.local.md".to_owned()));
        assert!(got.contains(&"~/my_repo/CLAUDE.md".to_owned()));
        assert!(got.contains(&"~/my_repo/.claude/rules/a.md".to_owned()));
        assert!(!got
            .iter()
            .any(|t| t.ends_with("b.md") || t.ends_with("AGENTS.md")));

        ctx.driver = Some("codex");
        write(&ctx.folder.join("AGENTS.override.md"), "override");
        write(&ctx.folder.join("AGENTS.md"), "not read");
        assert_eq!(
            titles(&ctx.instructions()),
            ["~/my_repo/AGENTS.md", "AGENTS.override.md"]
        );

        ctx.driver = Some("vibe");
        assert!(titles(&ctx.instructions()).is_empty(), "folder not trusted");

        ctx.driver = None;
        assert_eq!(ctx.instructions()["available"], false);
    }

    #[test]
    fn refuses_what_is_not_in_the_list() {
        let (tmp, ctx) = setup("claude");
        let secret = tmp.path().join("secret.md");
        write(&secret, "secret");
        write(&ctx.folder.join("CLAUDE.md"), "ok");
        let good = id_of(&ctx.folder.join("CLAUDE.md"));
        assert_eq!(ctx.text("instructions", &good).unwrap()["text"], "ok");
        for bad in [
            id_of(&secret),
            "../secret.md".to_owned(),
            secret.to_string_lossy().into_owned(),
        ] {
            assert!(ctx.text("instructions", &bad).is_none());
            assert!(ctx.text("memory", &bad).is_none());
        }
        assert!(ctx.text("files", &good).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_cannot_lead_out() {
        let (tmp, ctx) = setup("claude");
        let secret = tmp.path().join("secret.md");
        write(&secret, "secret");
        std::os::unix::fs::symlink(&secret, ctx.folder.join("CLAUDE.md")).unwrap();
        let memory = ctx.memory_dir().unwrap();
        std::fs::create_dir_all(&memory).unwrap();
        std::os::unix::fs::symlink(&secret, memory.join("a.md")).unwrap();
        std::os::unix::fs::symlink(&secret, ctx.folder.join("out.md")).unwrap();
        assert!(ctx.instruction_files().unwrap().is_empty());
        assert!(ctx.memory_files().is_empty());
        assert!(ctx.new_files(1, None).0.is_empty());
    }

    #[test]
    fn memory_is_the_repository_s() {
        let (_tmp, ctx) = setup("claude");
        let repo = ctx.folder.parent().unwrap().to_path_buf();
        let dir = ctx
            .home()
            .join(".claude/projects")
            .join(project_dir_name(&repo.to_string_lossy()))
            .join("memory");
        assert_eq!(ctx.memory_dir().unwrap(), dir);
        assert_eq!(project_dir_name("/a/my_repo.x"), "-a-my-repo-x");
        write(&dir.join("MEMORY.md"), "- index");
        write(
            &dir.join("rule.md"),
            "---\nname: A rule\ndescription: Short\n---\nBody",
        );
        let m = ctx.memory();
        assert_eq!(titles(&m), ["MEMORY.md", "A rule"]);
        assert_eq!(m["items"][1]["excerpt"], "Short");
        // a project setting does not move what Nemos reads
        write(
            &repo.join(".claude/settings.json"),
            r#"{"autoMemoryDirectory":"/tmp"}"#,
        );
        assert!(ctx.memory_dir().is_err());
    }

    #[test]
    fn connectors_hold_no_secret() {
        let (_tmp, mut ctx) = setup("claude");
        let repo = ctx.folder.parent().unwrap().to_path_buf();
        let server = json!({
            "command": "SECRET-cmd", "args": ["--token=SECRET"], "env": { "K": "SECRET" },
            "url": "https://SECRET@example.com/?k=SECRET", "headers": { "Authorization": "SECRET" },
            "type": "SECRET",
        });
        let mut projects = Map::new();
        projects.insert(
            repo.to_string_lossy().into_owned(),
            json!({ "mcpServers": { "here": server.clone() }, "disabledMcpServers": ["global"] }),
        );
        write(
            &ctx.home().join(".claude.json"),
            &json!({ "mcpServers": { "global": server.clone() }, "projects": projects })
                .to_string(),
        );
        write(
            &repo.join(".mcp.json"),
            &json!({ "mcpServers": { "shared": server } }).to_string(),
        );
        let c = ctx.connectors();
        assert_eq!(titles(&c), ["global", "shared", "here"]);
        assert_eq!(c["items"][0]["disabled"], true);
        assert!(!c.to_string().contains("SECRET"), "{c}");

        let toml = "[mcp_servers.a]\ncommand = \"SECRET\"\nenv = { K = \"SECRET\" }\n";
        write(&ctx.home().join(".codex/config.toml"), toml);
        ctx.driver = Some("codex");
        let c = ctx.connectors();
        assert_eq!(titles(&c), ["a"]);
        assert!(!c.to_string().contains("SECRET"));

        let toml = "[[mcp_servers]]\nname = \"v\"\ntransport = \"http\"\nurl = \"SECRET\"\n";
        write(&ctx.home().join(".vibe/config.toml"), toml);
        ctx.driver = Some("vibe");
        assert_eq!(ctx.connectors()["items"][0]["type"], "http");

        write(
            &repo.join("opencode.jsonc"),
            "{ // c\n \"mcp\": { \"o\": { \"type\": \"remote\", \"url\": \"https://x//SECRET\", }, }, }",
        );
        ctx.driver = Some("opencode");
        let c = ctx.connectors();
        assert_eq!(titles(&c), ["o"]);
        assert!(!c.to_string().contains("SECRET"));

        write(
            &ctx.home().join(".gemini/config/mcp_config.json"),
            "SECRET{",
        );
        ctx.driver = Some("agy");
        let c = ctx.connectors();
        assert_eq!(c["unreadable"].as_array().unwrap().len(), 1);
        assert!(!c.to_string().contains("SECRET"));
    }

    #[test]
    fn writes_only_over_what_was_read() {
        let (tmp, ctx) = setup("claude");
        let f = ctx.folder.join("CLAUDE.md");
        write(&f, "one\r\ntwo\r\n");
        let backups = tmp.path().join("backups");
        let id = id_of(&f);
        let read = ctx.text("instructions", &id).unwrap();
        let version = string(read.get("version"));
        assert_eq!(read["editable"], true);
        assert_eq!(read["deletable"], false);

        std::fs::write(&f, "changed by the harness").unwrap();
        let no = ctx.save("instructions", &id, "mine", &version, &backups);
        assert_eq!(no, Err(Refusal::Changed));
        assert_eq!(
            std::fs::read_to_string(&f).unwrap(),
            "changed by the harness"
        );

        std::fs::write(&f, "one\r\ntwo\r\n").unwrap();
        let next = ctx
            .save("instructions", &id, "one\nthree\n", &version, &backups)
            .unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "one\r\nthree\r\n");
        assert_eq!(
            ctx.text("instructions", &id).unwrap()["version"],
            next.as_str()
        );
        let copies: Vec<_> = std::fs::read_dir(&backups).unwrap().flatten().collect();
        assert_eq!(copies.len(), 1);
        assert_eq!(
            std::fs::read_to_string(copies[0].path()).unwrap(),
            "one\r\ntwo\r\n"
        );
        // no temporary file is left beside it
        assert_eq!(std::fs::read_dir(&ctx.folder).unwrap().count(), 1);

        let other = tmp.path().join("secret.md");
        write(&other, "secret");
        let no = ctx.save(
            "instructions",
            &id_of(&other),
            "x",
            &version_of(b"secret"),
            &backups,
        );
        assert_eq!(no, Err(Refusal::Unknown));
        assert_eq!(std::fs::read_to_string(&other).unwrap(), "secret");
    }

    #[test]
    fn deletes_a_memory_and_its_line() {
        let (tmp, ctx) = setup("claude");
        let dir = ctx.memory_dir().unwrap();
        write(&dir.join("MEMORY.md"), "- [A](a.md) — x\n- [B](b.md) — y\n");
        write(&dir.join("a.md"), "a");
        let backups = tmp.path().join("backups");
        let index = id_of(&dir.join("MEMORY.md"));
        let version = string(ctx.text("memory", &index).unwrap().get("version"));
        assert_eq!(
            ctx.delete(&index, &version, &backups),
            Err(Refusal::ReadOnly)
        );
        let id = id_of(&dir.join("a.md"));
        assert_eq!(ctx.delete(&id, "old", &backups), Err(Refusal::Changed));
        ctx.delete(&id, &version_of(b"a"), &backups).unwrap();
        assert!(!dir.join("a.md").exists());
        assert_eq!(
            std::fs::read_to_string(dir.join("MEMORY.md")).unwrap(),
            "- [B](b.md) — y\n"
        );
        assert_eq!(std::fs::read_dir(&backups).unwrap().count(), 2);
    }

    #[test]
    fn finds_the_new_files() {
        let (_tmp, ctx) = setup("claude");
        for f in [
            "old.txt",
            "new.html",
            "out/shot.PNG",
            "node_modules/x.js",
            ".cache/y",
            "CLAUDE.md",
        ] {
            write(&ctx.folder.join(f), "x");
        }
        let old = std::fs::File::options()
            .write(true)
            .open(ctx.folder.join("old.txt"))
            .unwrap();
        old.set_modified(UNIX_EPOCH + Duration::from_secs(1000))
            .unwrap();
        let names = |v: (Vec<NewFile>, bool)| {
            let mut n: Vec<String> = v.0.into_iter().map(|f| f.rel).collect();
            n.sort();
            n
        };
        assert_eq!(
            names(ctx.new_files(2_000_000, None)),
            ["new.html", "out/shot.PNG"]
        );
        let listed = ["new.html", "old.txt", "../../secret", "node_modules/x.js"];
        let listed = listed.map(str::to_owned).to_vec();
        assert_eq!(names(ctx.new_files(2_000_000, Some(listed))), ["new.html"]);
        assert_eq!(kind_of("out/shot.PNG"), "image");
        assert!(openable("a.html") && !openable("a.exe") && !openable("run.sh"));
        let run = ctx.folder.join("run.sh");
        let (_, args) = open_command(&run, false, "linux");
        assert_eq!(args, [std::ffi::OsString::from(&ctx.folder)]);
    }
}
