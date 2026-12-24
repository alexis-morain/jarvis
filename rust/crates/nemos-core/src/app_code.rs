use std::collections::HashMap;
use std::path::PathBuf;

use regex::Regex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::js::{number, string, truncate_chars};

pub const PRESETS: [(&str, &str, &str); 5] = [
    ("claude", "Claude Code", "claude"),
    ("codex", "Codex", "codex"),
    ("opencode", "OpenCode", "opencode"),
    ("antigravity", "Antigravity", "agy"),
    ("vibe", "Vibe CLI", "vibe"),
];
const MAX_HARNESSES: usize = 12;
const MAX_FOLDERS: usize = 50;
pub const MAX_SESSIONS: usize = 200;
const STATES: [&str; 3] = ["done", "error", "idle"];

static SEQ: AtomicU64 = AtomicU64::new(0);

pub fn new_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let mut h = Sha256::new();
    h.update(nanos.to_le_bytes());
    h.update(seq.to_le_bytes());
    let digest = h.finalize();
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    hex[..12].to_owned()
}

fn has_control(s: &str) -> bool {
    s.chars().any(|c| c.is_control())
}

pub fn base_name(p: &str) -> String {
    let trimmed = p.trim_end_matches(['/', '\\']);
    let last = trimmed.rsplit(['/', '\\']).next().unwrap_or("");
    if last.is_empty() && !p.is_empty() {
        p.to_owned()
    } else {
        last.to_owned()
    }
}

pub fn clean_command(raw: &str) -> String {
    let s: String = raw.trim().chars().take(200).collect();
    if s.is_empty() || has_control(&s) {
        return String::new();
    }
    if s.chars().any(|c| {
        c.is_whitespace()
            || matches!(
                c,
                '"' | '\''
                    | '`'
                    | '|'
                    | '<'
                    | '>'
                    | '&'
                    | ';'
                    | '$'
                    | '('
                    | ')'
                    | '{'
                    | '}'
                    | '['
                    | ']'
                    | '!'
            )
    }) {
        return String::new();
    }
    s
}

/// Is the path absolute for that platform? (path.win32/path.posix isAbsolute)
fn is_abs(p: &str, win32: bool) -> bool {
    let b = p.as_bytes();
    if b.is_empty() {
        return false;
    }
    if win32 {
        if b[0] == b'/' || b[0] == b'\\' {
            return true;
        }
        b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'/' || b[2] == b'\\')
    } else {
        b[0] == b'/'
    }
}

fn join_path(dir: &str, name: &str, win32: bool) -> String {
    if dir.ends_with(['/', '\\']) {
        format!("{dir}{name}")
    } else {
        format!("{dir}{}{name}", if win32 { '\\' } else { '/' })
    }
}

/// The full path of the command: a plain walk of PATH (+ PATHEXT on Windows), no `where`, no shell,
/// no exec. A command given as a full path is kept when the file exists. "" when not found.
/// Port of app-code.js `resolveInPath` (platform and env are given so it can be tested anywhere).
pub fn resolve_in_path(command: &str, platform: &str, env: &HashMap<String, String>) -> String {
    let win32 = platform == "win32";
    let raw = command.trim();
    // a full path may hold spaces (C:\Program Files\…); a bare name must stay a clean program name
    let c = if is_abs(raw, win32) && !has_control(raw) && !raw.contains('"') {
        raw.to_owned()
    } else {
        clean_command(raw)
    };
    if c.is_empty() {
        return String::new();
    }
    let is_file = |f: &str| std::fs::metadata(f).map(|m| m.is_file()).unwrap_or(false);
    let exts: Vec<String> = if win32 {
        env.get("PATHEXT")
            .map(String::as_str)
            .unwrap_or(".COM;.EXE;.BAT;.CMD")
            .split(';')
            .filter(|x| x.starts_with('.'))
            .map(str::to_lowercase)
            .collect()
    } else {
        vec![String::new()]
    };
    if is_abs(&c, win32) {
        if is_file(&c) {
            return c;
        }
        for ext in &exts {
            if !ext.is_empty() && is_file(&format!("{c}{ext}")) {
                return format!("{c}{ext}");
            }
        }
        return String::new();
    }
    let path = env
        .get("PATH")
        .or_else(|| env.get("Path"))
        .cloned()
        .unwrap_or_default();
    let sep = if win32 { ';' } else { ':' };
    for dir in path.split(sep).filter(|d| !d.is_empty()) {
        for ext in &exts {
            let f = join_path(dir, &format!("{c}{ext}"), win32);
            if is_file(&f) {
                return f;
            }
        }
    }
    String::new()
}

pub fn detect_in_path(command: &str, platform: &str, env: &HashMap<String, String>) -> bool {
    !resolve_in_path(command, platform, env).is_empty()
}

pub const MAX_QUESTION: usize = 20000;

fn control_re() -> &'static Regex {
    crate::regex_once::optional_regex(r"[\u0000-\u001f\u007f]").unwrap()
}

fn question_control_re() -> &'static Regex {
    crate::regex_once::optional_regex(r"[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f]").unwrap()
}

fn spaces_re() -> &'static Regex {
    crate::regex_once::optional_regex(r"\s+").unwrap()
}

/// The title of a session started without a message.
pub fn title_of(text: &str) -> String {
    let t = spaces_re().replace_all(text, " ").trim().to_owned();
    if t.chars().count() > 70 {
        let cut: String = t.chars().take(69).collect();
        format!("{}.", cut.trim())
    } else {
        t
    }
}

/// A message: plain text — line breaks and tabs allowed, no other control character (#432).
pub fn check_question(raw: &str) -> Value {
    let s = raw.trim().to_owned();
    if s.is_empty() {
        return json!({ "error": "Écris d'abord ton message." });
    }
    let len = s.encode_utf16().count();
    if len > MAX_QUESTION {
        return json!({ "error": format!("Message trop long ({len} caractères, {MAX_QUESTION} au plus).") });
    }
    if question_control_re().is_match(&s) {
        return json!({ "error": "Message refusé : caractères de contrôle interdits." });
    }
    json!({ "text": s })
}

/// The absolute path, `..` and `.` resolved, like `path.resolve`.
pub fn absolutize(p: &str) -> PathBuf {
    let path = PathBuf::from(p);
    let abs = if path.is_absolute() {
        path
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    };
    let mut out = PathBuf::new();
    for c in abs.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// The folder a discussion may open: a real directory, no quote, no control character.
pub fn check_folder(raw: &str) -> Value {
    let p: String = raw.trim().chars().take(500).collect();
    if p.is_empty() || control_re().is_match(&p) || p.contains('"') {
        return json!({ "error": "Dossier refusé : chemin invalide." });
    }
    let Ok(meta) = std::fs::metadata(absolutize(&p)) else {
        return json!({ "error": "Ce dossier n'existe pas sur cet ordinateur." });
    };
    if !meta.is_dir() {
        return json!({ "error": "Ce chemin n'est pas un dossier." });
    }
    json!({ "path": absolutize(&p).to_string_lossy() })
}

fn cmd_meta_re() -> &'static Regex {
    crate::regex_once::optional_regex(r#"([()\]\[%!^"`<>&|;, *?])"#).unwrap()
}

/// One argument for a cmd.exe line, quoted the way the C runtime reads it, then every cmd character
/// escaped twice (an npm shim passes %* on to node, and that second line is read by cmd.exe again).
fn cmd_arg(arg: &str) -> String {
    let a = crate::regex_once::optional_regex(r#"(\\*)""#)
        .unwrap()
        .replace_all(arg, "$1$1\\\"");
    let a = crate::regex_once::optional_regex(r"(\\*)$")
        .unwrap()
        .replace_all(&a, "$1$1");
    let quoted = format!("\"{a}\"");
    let once = cmd_meta_re().replace_all(&quoted, "^$1");
    cmd_meta_re().replace_all(&once, "^$1").to_string()
}

/// How to start a harness (#433): its full path, never a lookup in the discussion's folder.
pub fn spawn_spec(
    command: &str,
    args: &[String],
    platform: &str,
    env: &HashMap<String, String>,
) -> Option<crate::chat::SpawnSpec> {
    let file = resolve_in_path(command, platform, env);
    if file.is_empty() {
        return None;
    }
    if platform == "win32"
        && crate::regex_once::optional_regex(r"(?i)\.(cmd|bat)$")
            .unwrap()
            .is_match(&file)
    {
        let mut parts = vec![cmd_meta_re().replace_all(&file, "^$1").to_string()];
        for a in args {
            let cleaned = crate::regex_once::optional_regex(r"\r?\n|\r")
                .unwrap()
                .replace_all(a, " ");
            parts.push(cmd_arg(&cleaned));
        }
        let cmd = env
            .get("ComSpec")
            .or_else(|| env.get("COMSPEC"))
            .cloned()
            .unwrap_or_else(|| "cmd.exe".to_owned());
        return Some(crate::chat::SpawnSpec {
            cmd,
            args: vec![
                "/d".to_owned(),
                "/s".to_owned(),
                "/c".to_owned(),
                format!("\"{}\"", parts.join(" ")),
            ],
            verbatim: true,
        });
    }
    Some(crate::chat::SpawnSpec {
        cmd: file,
        args: args.to_vec(),
        verbatim: false,
    })
}

/// Where to open a terminal on this computer (voie A, #344).
pub struct TerminalCommand {
    pub cmd: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
}

pub fn terminal_command(
    command: &str,
    folder: &str,
    platform: &str,
    env: &HashMap<String, String>,
    extra: &[String],
) -> Result<TerminalCommand, String> {
    let mut line = vec![command.to_owned()];
    line.extend(extra.iter().cloned());
    let line = line.join(" ");
    if platform == "win32" {
        if detect_in_path("wt", platform, env) {
            let mut args = vec!["-d".to_owned(), folder.to_owned(), command.to_owned()];
            args.extend(extra.iter().cloned());
            return Ok(TerminalCommand {
                cmd: "wt".to_owned(),
                args,
                cwd: None,
            });
        }
        return Ok(TerminalCommand {
            cmd: "cmd.exe".to_owned(),
            args: vec!["/K".to_owned(), line],
            cwd: Some(folder.to_owned()),
        });
    }
    if platform == "darwin" {
        let escaped = folder.replace('\\', "\\\\").replace('"', "");
        let shell = format!("cd {escaped} && {line}");
        let dirs: Vec<String> = [
            env.get("NEMOS_APPS_DIR").cloned().unwrap_or_default(),
            "/Applications".to_owned(),
            "/System/Applications/Utilities".to_owned(),
            "/Applications/Utilities".to_owned(),
        ]
        .into_iter()
        .filter(|d| !d.is_empty())
        .collect();
        let has = |a: &str| {
            dirs.iter()
                .any(|d| std::path::Path::new(d).join(a).exists())
        };
        let app = if has("Terminal.app") {
            "Terminal"
        } else if has("iTerm.app") {
            "iTerm"
        } else {
            ""
        };
        if app.is_empty() {
            return Err("Aucun terminal trouvé sur cet ordinateur.".to_owned());
        }
        return Ok(TerminalCommand {
            cmd: "osascript".to_owned(),
            args: vec![
                "-e".to_owned(),
                format!("tell application \"{app}\" to do script \"{shell}\""),
            ],
            cwd: None,
        });
    }
    let names: Vec<String> = [
        env.get("TERMINAL")
            .map(|s| s.trim().to_owned())
            .unwrap_or_default(),
        "gnome-terminal".to_owned(),
        "konsole".to_owned(),
        "xterm".to_owned(),
    ]
    .into_iter()
    .filter(|n| !n.is_empty())
    .collect();
    let Some(found) = names.into_iter().find(|n| detect_in_path(n, platform, env)) else {
        return Err("Aucun terminal trouvé sur cet ordinateur.".to_owned());
    };
    if found == "gnome-terminal" {
        let mut args = vec![
            format!("--working-directory={folder}"),
            "--".to_owned(),
            command.to_owned(),
        ];
        args.extend(extra.iter().cloned());
        return Ok(TerminalCommand {
            cmd: found,
            args,
            cwd: None,
        });
    }
    if found == "konsole" {
        let mut args = vec![
            "--workdir".to_owned(),
            folder.to_owned(),
            "-e".to_owned(),
            command.to_owned(),
        ];
        args.extend(extra.iter().cloned());
        return Ok(TerminalCommand {
            cmd: found,
            args,
            cwd: None,
        });
    }
    let mut args = vec!["-e".to_owned(), command.to_owned()];
    args.extend(extra.iter().cloned());
    Ok(TerminalCommand {
        cmd: found,
        args,
        cwd: Some(folder.to_owned()),
    })
}

/// Launches that terminal, detached so it survives Nemos (#344).
pub fn launch_terminal(
    command: &str,
    folder: &str,
    extra: &[String],
    env: &HashMap<String, String>,
) -> Value {
    let platform = crate::updater::platform();
    let tc = match terminal_command(command, folder, platform, env, extra) {
        Ok(t) => t,
        Err(e) => return json!({ "error": e }),
    };
    let mut c = std::process::Command::new(&tc.cmd);
    c.args(&tc.args);
    if let Some(cwd) = &tc.cwd {
        c.current_dir(cwd);
    }
    c.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    match c.spawn() {
        Ok(child) => {
            let via = crate::app_code::base_name(&tc.cmd);
            drop(child);
            json!({ "ok": true, "via": via })
        }
        Err(_) => json!({ "error": "Impossible d'ouvrir le terminal.".to_owned() }),
    }
}

/// A folder or file picker (server.js `pickFolder`). Blocking: the dialog is modal.
pub fn pick_folder(start: &str, title: &str, file: bool, env: &HashMap<String, String>) -> Value {
    let platform = crate::updater::platform();
    let t: String = if title.trim().is_empty() {
        "Dossier de tes notes".to_owned()
    } else {
        title.chars().take(200).collect()
    };
    let home = env
        .get("USERPROFILE")
        .or_else(|| env.get("HOME"))
        .cloned()
        .unwrap_or_default();
    let from = if !start.is_empty() && std::path::Path::new(start).exists() {
        start.to_owned()
    } else {
        home
    };
    if platform != "win32" {
        if platform == "darwin" {
            let kind = if file { "file" } else { "folder" };
            let script = format!("POSIX path of (choose {kind} with prompt (item 1 of argv) default location (POSIX file (item 2 of argv)))");
            return match std::process::Command::new("osascript")
                .args([
                    "-e",
                    "on run argv",
                    "-e",
                    &script,
                    "-e",
                    "end run",
                    &t,
                    &from,
                ])
                .output()
            {
                Ok(o) => trim_dir(&String::from_utf8_lossy(&o.stdout), o.status.code()),
                Err(_) => json!({ "unsupported": true }),
            };
        }
        if detect_in_path("zenity", platform, env) {
            let mut args = vec!["--file-selection".to_owned()];
            if !file {
                args.push("--directory".to_owned());
            }
            args.push(format!("--title={t}"));
            args.push(format!("--filename={from}/"));
            return run_picker("zenity", &args);
        }
        if detect_in_path("kdialog", platform, env) {
            return run_picker(
                "kdialog",
                &[
                    "--title".to_owned(),
                    t,
                    if file {
                        "--getopenfilename".to_owned()
                    } else {
                        "--getexistingdirectory".to_owned()
                    },
                    from,
                ],
            );
        }
        return json!({ "unsupported": true });
    }
    // Windows: the values go through environment variables, never into the script text
    let open = if file {
        "$f=New-Object System.Windows.Forms.OpenFileDialog;$f.Title=$env:NEMOS_PICK_TITLE;$f.InitialDirectory=$env:NEMOS_PICK_START;"
    } else {
        "$f=New-Object System.Windows.Forms.FolderBrowserDialog;$f.Description=$env:NEMOS_PICK_TITLE;$f.ShowNewFolderButton=$true;if($env:NEMOS_PICK_START -and (Test-Path -LiteralPath $env:NEMOS_PICK_START)){$f.SelectedPath=$env:NEMOS_PICK_START};"
    };
    let pick = if file { "FileName" } else { "SelectedPath" };
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms;[Console]::OutputEncoding=[Text.Encoding]::UTF8;{open}$o=New-Object System.Windows.Forms.Form -Property @{{TopMost=$true}};if($f.ShowDialog($o) -eq 'OK'){{Write-Output $f.{pick}}}"
    );
    let mut c = std::process::Command::new("powershell.exe");
    c.args([
        "-NoProfile",
        "-STA",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        &script,
    ]);
    c.env("NEMOS_PICK_START", start);
    c.env("NEMOS_PICK_TITLE", &t);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    match c.output() {
        Ok(o) => {
            let dir = String::from_utf8_lossy(&o.stdout).trim().to_owned();
            if dir.is_empty() {
                json!({ "cancelled": true })
            } else {
                json!({ "dir": dir })
            }
        }
        Err(_) => json!({ "cancelled": true }),
    }
}

fn trim_dir(out: &str, code: Option<i32>) -> Value {
    let mut dir = out.trim().to_owned();
    if dir.ends_with('/') && dir.len() > 1 {
        dir.pop();
    }
    if !dir.is_empty() {
        json!({ "dir": dir })
    } else if code == Some(1) {
        json!({ "cancelled": true })
    } else {
        json!({ "unsupported": true })
    }
}

fn run_picker(cmd: &str, args: &[String]) -> Value {
    match std::process::Command::new(cmd).args(args).output() {
        Ok(o) => trim_dir(&String::from_utf8_lossy(&o.stdout), o.status.code()),
        Err(_) => json!({ "unsupported": true }),
    }
}

pub fn clean_args(args: Option<&Value>) -> Option<Vec<String>> {
    let list = args?.as_array()?;
    let mut out = Vec::new();
    for a in list.iter().take(8) {
        let s: String = string(Some(a)).chars().take(300).collect();
        if s.is_empty() || has_control(&s) {
            return None;
        }
        out.push(s);
    }
    Some(out)
}

pub fn normalize_harnesses(raw: Option<&Value>) -> Vec<Value> {
    let mut out: Vec<Map<String, Value>> = Vec::new();
    for h in raw
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(MAX_HARNESSES)
    {
        let Some(obj) = h.as_object() else {
            continue;
        };
        let command = clean_command(&string(obj.get("command")));
        if command.is_empty() {
            continue;
        }
        if out
            .iter()
            .any(|x| string(x.get("command")).to_lowercase() == command.to_lowercase())
        {
            continue;
        }
        let args = clean_args(obj.get("args")).unwrap_or_default();
        let id = {
            let raw_id = string(obj.get("id"));
            let ok = !raw_id.is_empty()
                && raw_id.len() <= 40
                && raw_id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-');
            if ok && !out.iter().any(|x| string(x.get("id")) == raw_id) {
                raw_id
            } else {
                new_id()
            }
        };
        let name = {
            let n = truncate_chars(string(obj.get("name")).trim(), 60);
            if n.is_empty() {
                base_name(&command)
            } else {
                n
            }
        };
        let mut entry = Map::new();
        entry.insert("id".to_owned(), Value::String(id));
        entry.insert("name".to_owned(), Value::String(name));
        entry.insert("command".to_owned(), Value::String(command));
        entry.insert(
            "args".to_owned(),
            Value::Array(args.into_iter().map(Value::String).collect()),
        );
        out.push(entry);
    }
    out.into_iter().map(Value::Object).collect()
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

pub fn normalize_folders(raw: Option<&Value>) -> Vec<Value> {
    let mut out: Vec<Map<String, Value>> = Vec::new();
    for f in raw
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(MAX_FOLDERS)
    {
        let Some(obj) = f.as_object() else {
            continue;
        };
        let p = truncate_chars(string(obj.get("path")).trim(), 500);
        if p.is_empty() || has_control(&p) || p.contains('"') {
            continue;
        }
        if out
            .iter()
            .any(|x| string(x.get("path")).to_lowercase() == p.to_lowercase())
        {
            continue;
        }
        let id = {
            let raw_id = string(obj.get("id"));
            if valid_id(&raw_id) && !out.iter().any(|x| string(x.get("id")) == raw_id) {
                raw_id
            } else {
                new_id()
            }
        };
        let name = {
            let n = truncate_chars(string(obj.get("name")).trim(), 120);
            if n.is_empty() {
                base_name(&p)
            } else {
                n
            }
        };
        let added_at = {
            let n = number(obj.get("addedAt"));
            if n > 0.0 {
                n.floor() as i64
            } else {
                now_ms()
            }
        };
        let mut entry = Map::new();
        entry.insert("id".to_owned(), Value::String(id));
        entry.insert("path".to_owned(), Value::String(p));
        entry.insert("name".to_owned(), Value::String(name));
        entry.insert(
            "harnessId".to_owned(),
            Value::String(truncate_chars(&string(obj.get("harnessId")), 40)),
        );
        entry.insert("addedAt".to_owned(), json!(added_at));
        out.push(entry);
    }
    out.into_iter().map(Value::Object).collect()
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn normalize_sessions(raw: Option<&Value>) -> Vec<Value> {
    let mut out: Vec<Map<String, Value>> = Vec::new();
    let mut ids = std::collections::HashSet::new();
    for f in raw.and_then(Value::as_array).into_iter().flatten() {
        if out.len() >= MAX_SESSIONS {
            break;
        }
        let Some(obj) = f.as_object() else {
            continue;
        };
        let p = truncate_chars(string(obj.get("path")).trim(), 500);
        if p.is_empty() || has_control(&p) || p.contains('"') {
            continue;
        }
        let id = {
            let raw_id = string(obj.get("id"));
            if valid_id(&raw_id) && !ids.contains(&raw_id) {
                raw_id
            } else {
                new_id()
            }
        };
        ids.insert(id.clone());
        let created = {
            let c = number(obj.get("createdAt"));
            if c > 0.0 {
                c.floor() as i64
            } else {
                let a = number(obj.get("addedAt"));
                if a > 0.0 {
                    a.floor() as i64
                } else {
                    now_ms()
                }
            }
        };
        let updated = {
            let u = number(obj.get("updatedAt"));
            if u > 0.0 {
                u.floor() as i64
            } else {
                created
            }
        };
        let title = truncate_chars(
            &string(obj.get("title"))
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
            120,
        );
        let model = string(obj.get("model"));
        let model_ok = {
            let chars: Vec<char> = model.chars().collect();
            !chars.is_empty()
                && chars.len() <= 120
                && chars[0].is_ascii_alphanumeric()
                && chars[1..].iter().all(|c| {
                    c.is_ascii_alphanumeric()
                        || matches!(c, '_' | '.' | ':' | '/' | '@' | '[' | ']' | '-')
                })
        };
        let sid = string(obj.get("sid"));
        let sid_ok = {
            let chars: Vec<char> = sid.chars().collect();
            chars.len() >= 8
                && chars.len() <= 100
                && chars[0].is_ascii_alphanumeric()
                && chars[1..]
                    .iter()
                    .all(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        };
        let state_raw = string(obj.get("state"));
        let state = match state_raw.as_str() {
            "waiting" => "done",
            s if STATES.contains(&s) => s,
            _ => "idle",
        };
        let mut entry = Map::new();
        entry.insert("id".to_owned(), Value::String(id));
        entry.insert("path".to_owned(), Value::String(p));
        entry.insert("title".to_owned(), Value::String(title));
        entry.insert(
            "harnessId".to_owned(),
            Value::String(truncate_chars(&string(obj.get("harnessId")), 40)),
        );
        entry.insert(
            "agentId".to_owned(),
            Value::String(truncate_chars(
                &{
                    let s = string(obj.get("agentId"));
                    if s.is_empty() {
                        "nemos".to_owned()
                    } else {
                        s
                    }
                },
                60,
            )),
        );
        entry.insert(
            "model".to_owned(),
            Value::String(if model_ok { model } else { String::new() }),
        );
        entry.insert(
            "sid".to_owned(),
            Value::String(if sid_ok { sid } else { String::new() }),
        );
        entry.insert("state".to_owned(), Value::String(state.to_owned()));
        entry.insert("createdAt".to_owned(), json!(created));
        entry.insert("updatedAt".to_owned(), json!(updated));
        // the files as they were at the last request, and as they were before an undo (code_git.rs)
        for key in ["turn", "redo"] {
            let tree = string(obj.get(key));
            if crate::code_git::valid_tree(&tree) {
                entry.insert(key.to_owned(), json!(tree));
            }
        }
        if obj.get("readOnly") == Some(&Value::Bool(true)) {
            entry.insert("readOnly".to_owned(), json!(true));
        }
        // the copy of the repository made for this session, and its branch
        let worktree = string(obj.get("worktree"));
        if !worktree.is_empty() && worktree.chars().count() <= 500 && !has_control(&worktree) {
            entry.insert("worktree".to_owned(), json!(worktree));
            let branch = truncate_chars(&string(obj.get("branch")), 120);
            entry.insert("branch".to_owned(), json!(branch));
        }
        out.push(entry);
    }
    out.into_iter().map(Value::Object).collect()
}

pub fn settings(s: &Value) -> Value {
    let st = if s.is_object() { s } else { &Value::Null };
    let own = normalize_harnesses(st.get("codeHarnesses"));
    let harnesses = if own.is_empty() {
        let presets: Vec<Value> = PRESETS
            .iter()
            .map(|(id, name, command)| json!({ "id": id, "name": name, "command": command, "args": [] }))
            .collect();
        normalize_harnesses(Some(&Value::Array(presets)))
    } else {
        own
    };
    let folders = normalize_folders(st.get("codeFolders"));
    let sessions_raw = match st.get("codeSessions") {
        Some(v) if v.is_array() => v.clone(),
        _ => Value::Array(folders.clone()),
    };
    let sessions = normalize_sessions(Some(&sessions_raw));
    let last = string(st.get("codeLastHarness"));
    let last_harness = if harnesses.iter().any(|h| string(h.get("id")) == last) {
        last
    } else {
        harnesses
            .first()
            .map(|h| string(h.get("id")))
            .unwrap_or_default()
    };
    json!({
        "harnesses": harnesses,
        "folders": folders,
        "sessions": sessions,
        "lastHarness": last_harness,
    })
}

/// The app Code part of the normalized settings (Node's `readSettings().appCode`).
pub fn state(settings: &Value) -> Value {
    settings
        .get("appCode")
        .filter(|v| v.is_object())
        .cloned()
        .unwrap_or_else(|| crate::app_code::settings(settings))
}

/// What the patch gives wins, otherwise what the file kept (server.js appCodeSave).
pub fn save_part(raw: &Value, patch: &Value) -> Map<String, Value> {
    let pick = |key: &str| -> Value {
        patch
            .get(key)
            .cloned()
            .unwrap_or_else(|| raw.get(key).cloned().unwrap_or(Value::Null))
    };
    let harnesses = normalize_harnesses(Some(&pick("codeHarnesses")));
    let folders = normalize_folders(Some(&pick("codeFolders")));
    let sessions = pick("codeSessions");
    let last = match pick("codeLastHarness") {
        Value::String(s) => s,
        _ => String::new(),
    };
    let last_harness = if harnesses.iter().any(|h| string(h.get("id")) == last) {
        last
    } else {
        harnesses
            .first()
            .map(|h| string(h.get("id")))
            .unwrap_or_default()
    };
    let mut out = Map::new();
    out.insert("codeHarnesses".to_owned(), Value::Array(harnesses));
    out.insert("codeFolders".to_owned(), Value::Array(folders));
    if sessions.is_array() {
        out.insert(
            "codeSessions".to_owned(),
            Value::Array(normalize_sessions(Some(&sessions))),
        );
    }
    out.insert("codeLastHarness".to_owned(), Value::String(last_harness));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("nemos-path-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// An npm shim (`codex.cmd`) goes through cmd.exe: its line must be built, not panic.
    #[test]
    fn a_cmd_shim_gets_an_escaped_line() {
        let dir = std::env::temp_dir().join(format!("nemos-shim-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let shim = dir.join("outil.cmd");
        std::fs::write(&shim, "@echo off").unwrap();
        let spec = spawn_spec(
            &shim.to_string_lossy(),
            &["a&b [c]".to_owned()],
            "win32",
            &HashMap::new(),
        );
        let _ = std::fs::remove_dir_all(&dir);
        let line = spec.expect("a line for cmd.exe").args.pop().unwrap();
        assert!(line.contains("a^^^&b^^^ ^^^[c^^^]"), "{line}");
    }

    #[test]
    fn tells_an_absolute_path_per_platform() {
        assert!(is_abs("/usr/bin", false));
        assert!(!is_abs("usr/bin", false));
        assert!(is_abs("C:\\bin", true));
        assert!(is_abs("c:/bin", true));
        assert!(is_abs("\\\\server\\share", true));
        assert!(is_abs("/bin", true));
        assert!(!is_abs("C:bin", true));
        assert!(!is_abs("", true));
    }

    #[test]
    fn joins_like_node() {
        assert_eq!(join_path("C:\\bin", "x.cmd", true), "C:\\bin\\x.cmd");
        assert_eq!(join_path("C:\\bin\\", "x.cmd", true), "C:\\bin\\x.cmd");
        assert_eq!(join_path("/usr/bin", "claude", false), "/usr/bin/claude");
    }

    #[cfg(unix)]
    #[test]
    fn walks_a_posix_path() {
        let d = temp_dir("posix");
        std::fs::write(d.join("claude"), "x").unwrap();
        let base = d.to_string_lossy().replace('\\', "/");
        let mut env = HashMap::new();
        env.insert("PATH".to_owned(), base.clone());
        assert_eq!(
            resolve_in_path("claude", "linux", &env),
            format!("{base}/claude")
        );
        assert!(detect_in_path("claude", "linux", &env));
        assert!(resolve_in_path("absent", "linux", &env).is_empty());
        assert!(!detect_in_path("absent", "linux", &env));
        // a command with a space or a quote is refused
        assert!(resolve_in_path("a b", "linux", &env).is_empty());
        assert!(resolve_in_path("a\"b", "linux", &env).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn keeps_a_full_path() {
        let d = temp_dir("abs");
        std::fs::write(d.join("claude"), "x").unwrap();
        let file = d.join("claude");
        let file = file.to_string_lossy().into_owned();
        let env = HashMap::new();
        assert_eq!(resolve_in_path(&file, "linux", &env), file);
        assert!(resolve_in_path(&format!("{file}-absent"), "linux", &env).is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn walks_a_windows_path() {
        let d = temp_dir("win");
        std::fs::write(d.join("claude.exe"), "x").unwrap();
        std::fs::write(d.join("codex.cmd"), "x").unwrap();
        let mut env = HashMap::new();
        env.insert("Path".to_owned(), d.to_string_lossy().into_owned());
        env.insert("PATHEXT".to_owned(), ".COM;.EXE;.BAT;.CMD".to_owned());
        assert_eq!(
            resolve_in_path("claude", "win32", &env),
            d.join("claude.exe").to_string_lossy()
        );
        assert!(resolve_in_path("codex", "win32", &env)
            .to_lowercase()
            .ends_with("codex.cmd"));
        assert!(resolve_in_path("absent", "win32", &env).is_empty());
        assert!(!detect_in_path("absent", "win32", &env));
    }
}
