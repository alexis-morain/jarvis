// The "Conversation" view of a Code session: the same session as the terminal, read from the harness's
// own file and shown as a chat. What is sent from there is typed into the pseudo-terminal. Nothing is
// copied: the file stays the only trace of the discussion.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::js::string;
use crate::{code_terminal, frontmatter};

/// The end of a session file that is read: enough for the latest exchanges, whatever its size.
const TAIL: u64 = 6 * 1024 * 1024;
const MAX_ITEMS: usize = 200;
const MAX_TEXT: usize = 60_000;
/// What a tool received or answered, once unfolded: 200 of them are sent together.
const MAX_DETAIL: usize = 4_000;
const UNREADABLE: &str =
    "La conversation n'existe que pour Claude Code et Codex : Nemos ne sait pas lire les fichiers de cet outil.";
const CHOICE: &str = "L'outil de code attend un choix dans son terminal.";

pub struct Ctx {
    /// The card's id, also the key of its terminal.
    pub id: String,
    /// The harness's own session id, "" while it has saved nothing.
    pub sid: String,
    pub driver: Option<&'static str>,
    pub folder: PathBuf,
    pub env: HashMap<String, String>,
}

impl Ctx {
    fn var(&self, name: &str) -> Option<&str> {
        self.env
            .get(name)
            .map(String::as_str)
            .filter(|v| !v.is_empty())
    }

    fn home_of(&self, var: &str, default: &str) -> PathBuf {
        match self.var(var) {
            Some(v) => PathBuf::from(v),
            None => PathBuf::from(
                self.var("HOME")
                    .or_else(|| self.var("USERPROFILE"))
                    .unwrap_or(""),
            )
            .join(default),
        }
    }

    fn file(&self) -> Option<PathBuf> {
        // Claude Code takes the card's id as its own at the first start
        let live = code_terminal::live_sid(&self.id);
        let sid = [live.as_str(), self.sid.as_str()]
            .into_iter()
            .find(|s| !s.is_empty())
            .map(str::to_owned);
        match self.driver {
            Some("claude") => {
                let sid = sid.unwrap_or_else(|| self.id.clone());
                if !crate::code_sessions::valid_sid(&sid) {
                    return None;
                }
                let projects = self
                    .home_of("CLAUDE_CONFIG_DIR", ".claude")
                    .join("projects");
                std::fs::read_dir(projects)
                    .ok()?
                    .flatten()
                    .map(|e| e.path().join(format!("{sid}.jsonl")))
                    .find(|f| f.is_file())
            }
            Some("codex") => {
                let sid = sid.filter(|s| crate::code_sessions::valid_sid(s))?;
                let root = self.home_of("CODEX_HOME", ".codex").join("sessions");
                find_ending(&root, &format!("{sid}.jsonl"), 3)
            }
            _ => None,
        }
    }
}

/// Codex files its logs by year, month and day.
fn find_ending(dir: &Path, end: &str, depth: u8) -> Option<PathBuf> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let path = e.path();
        if path.is_dir() {
            if depth > 0 {
                if let Some(f) = find_ending(&path, end, depth - 1) {
                    return Some(f);
                }
            }
        } else if e.file_name().to_string_lossy().ends_with(end) {
            return Some(path);
        }
    }
    None
}

/// The complete lines of the last `TAIL` bytes.
fn tail_of(file: &Path) -> String {
    let Ok(mut f) = std::fs::File::open(file) else {
        return String::new();
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let from = len.saturating_sub(TAIL);
    let _ = f.seek(SeekFrom::Start(from));
    let mut bytes = Vec::new();
    let _ = f.take(TAIL).read_to_end(&mut bytes);
    let start = if from > 0 {
        bytes.iter().position(|&c| c == b'\n').map_or(0, |i| i + 1)
    } else {
        0
    };
    String::from_utf8_lossy(&bytes[start..]).into_owned()
}

fn cut(text: &str, max: usize) -> String {
    let mut out: String = text.chars().take(max).collect();
    if out.len() < text.len() {
        out.push('…');
    }
    out
}

/// The text of a tool's answer: plain, in blocks, or Codex's `{"output": …}`.
fn output_of(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(s)) => serde_json::from_str::<Value>(s)
            .ok()
            .and_then(|v| v.get("output").and_then(Value::as_str).map(str::to_owned))
            .unwrap_or_else(|| s.clone()),
        Some(Value::Array(blocks)) => blocks
            .iter()
            .filter_map(|b| b.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// What a tool changes in a file: the text removed and the text added.
fn change_of(input: &Value) -> Option<Value> {
    let edits = match input.get("edits").and_then(Value::as_array) {
        Some(edits) => edits.iter().collect(),
        None => vec![input],
    };
    let join = |key: &str| {
        edits
            .iter()
            .filter_map(|e| e.get(key).and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let (old, mut new) = (join("old_string"), join("new_string"));
    // a whole file written
    if old.is_empty() && new.is_empty() && input.get("file_path").is_some() {
        new = string(input.get("content"));
    }
    (!old.is_empty() || !new.is_empty())
        .then(|| json!({ "old": cut(&old, MAX_DETAIL), "new": cut(&new, MAX_DETAIL) }))
}

/// The items of a discussion, and where each tool call is, to mark it when its result comes.
#[derive(Default)]
struct Talk {
    items: Vec<Value>,
    tools: HashMap<String, usize>,
}

impl Talk {
    fn say(&mut self, kind: &str, text: &str) {
        let text = text.trim();
        if !text.is_empty() {
            self.items
                .push(json!({ "kind": kind, "text": cut(text, MAX_TEXT) }));
        }
    }

    fn tool(&mut self, id: &str, name: &str, input: &Value) {
        let detail = [
            "command",
            "cmd",
            "file_path",
            "path",
            "pattern",
            "url",
            "query",
            "skill",
            "description",
            "prompt",
        ]
        .iter()
        .find_map(|k| match input.get(*k) {
            Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
            Some(Value::Array(a)) => Some(
                a.iter()
                    .map(|x| string(Some(x)))
                    .collect::<Vec<_>>()
                    .join(" "),
            ),
            _ => None,
        })
        .unwrap_or_else(|| input.as_str().unwrap_or("").to_owned());
        let mut item = json!({
            "kind": "tool", "id": id, "name": name, "detail": cut(detail.lines().next().unwrap_or(""), 200), "status": "run",
        });
        if let Some(change) = change_of(input) {
            item["change"] = change;
        }
        // the whole command, when its line above does not say it all
        let whole = detail.trim();
        if whole.lines().nth(1).is_some() || whole.chars().count() > 200 {
            item["input"] = json!(cut(whole, MAX_DETAIL));
        }
        // a plan or a question is something to read, not a line of log
        let plan = string(input.get("plan"));
        if !plan.is_empty() {
            item["draft"] = json!(cut(&plan, MAX_TEXT));
        }
        if let Some(questions) = input.get("questions").and_then(Value::as_array) {
            let mut text = String::new();
            for q in questions {
                text += &format!("**{}**\n", string(q.get("question")));
                for o in q
                    .get("options")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    text += &format!("- {}\n", string(o.get("label")));
                }
            }
            item["draft"] = json!(cut(&text, MAX_TEXT));
        }
        self.tools.insert(id.to_owned(), self.items.len());
        self.items.push(item);
    }

    fn result(&mut self, id: &str, failed: bool, content: Option<&Value>) {
        if let Some(item) = self.tools.get(id).and_then(|i| self.items.get_mut(*i)) {
            let output = output_of(content);
            if !output.trim().is_empty() {
                item["output"] = json!(cut(output.trim_end(), MAX_DETAIL));
            }
            item["status"] = json!(if failed { "error" } else { "ok" });
        }
    }

    /// What the user typed, without what the harness or Nemos wrapped around it.
    fn asked(&mut self, text: &str) {
        let stripped = crate::regex_once::optional_regex(
            r"<(consignes-nemos|system-reminder)>[\s\S]*?</(consignes-nemos|system-reminder)>",
        )
        .unwrap()
        .replace_all(text, "");
        let text = stripped.trim();
        let command = crate::regex_once::optional_regex(
            r"^<command-(?:name|message)>[\s\S]*?<command-name>|^<command-name>",
        )
        .unwrap();
        if command.is_match(text) {
            let tag = |name: &str| {
                text.split_once(&format!("<{name}>"))
                    .and_then(|(_, r)| r.split_once(&format!("</{name}>")))
                    .map_or("", |(v, _)| v.trim())
            };
            self.say(
                "user",
                &format!("{} {}", tag("command-name"), tag("command-args")),
            );
            return;
        }
        let technical = [
            "<local-command",
            "<bash-",
            "<task-notification>",
            "<environment_context>",
            "<user_instructions>",
            "# AGENTS.md",
            "Caveat: ",
        ];
        if !technical.iter().any(|p| text.starts_with(p)) {
            self.say("user", text);
        }
    }

    fn claude(&mut self, e: &Value) {
        let flag = |k: &str| e.get(k) == Some(&Value::Bool(true));
        if flag("isSidechain") || flag("isMeta") {
            return;
        }
        if flag("isCompactSummary") {
            self.items.push(json!({ "kind": "compact" }));
            return;
        }
        let kind = string(e.get("type"));
        let content = e.get("message").and_then(|m| m.get("content"));
        match (kind.as_str(), content) {
            ("user", Some(Value::String(s))) => self.asked(s),
            ("user" | "assistant", Some(Value::Array(blocks))) => {
                for b in blocks {
                    match string(b.get("type")).as_str() {
                        "text" if kind == "user" => self.asked(&string(b.get("text"))),
                        "text" => self.say("assistant", &string(b.get("text"))),
                        "tool_use" => self.tool(
                            &string(b.get("id")),
                            &string(b.get("name")),
                            b.get("input").unwrap_or(&Value::Null),
                        ),
                        "tool_result" => self.result(
                            &string(b.get("tool_use_id")),
                            b.get("is_error") == Some(&Value::Bool(true)),
                            b.get("content"),
                        ),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn codex(&mut self, e: &Value) {
        if string(e.get("type")) != "response_item" {
            return;
        }
        let Some(p) = e.get("payload") else {
            return;
        };
        let call = string(p.get("call_id"));
        match string(p.get("type")).as_str() {
            "message" => {
                let role = string(p.get("role"));
                for c in p
                    .get("content")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    match role.as_str() {
                        "user" => self.asked(&string(c.get("text"))),
                        "assistant" => self.say("assistant", &string(c.get("text"))),
                        _ => {}
                    }
                }
            }
            "function_call" => {
                let args = serde_json::from_str(&string(p.get("arguments"))).unwrap_or(Value::Null);
                self.tool(&call, &string(p.get("name")), &args);
            }
            "custom_tool_call" => self.tool(
                &call,
                &string(p.get("name")),
                p.get("input").unwrap_or(&Value::Null),
            ),
            "local_shell_call" => {
                self.tool(&call, "shell", p.get("action").unwrap_or(&Value::Null))
            }
            "function_call_output" | "custom_tool_call_output" => {
                self.result(&call, false, p.get("output"))
            }
            _ => {}
        }
    }
}

fn parse(driver: &str, text: &str) -> Vec<Value> {
    let mut talk = Talk::default();
    for line in text.lines() {
        let Ok(e) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if driver == "codex" {
            talk.codex(&e);
        } else {
            talk.claude(&e);
        }
    }
    let over = talk.items.len().saturating_sub(MAX_ITEMS);
    talk.items.split_off(over)
}

/// Whether the screen ends on a menu of the harness, where Enter would pick an answer.
fn menu_on_screen(bytes: &[u8]) -> bool {
    let plain = crate::regex_once::optional_regex(
        r"\x1b\[[0-?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b.",
    )
    .unwrap()
    .replace_all(&String::from_utf8_lossy(bytes), "")
    .to_lowercase();
    // letters only: terminals draw the spaces with cursor moves, and frames with long rules
    let letters: Vec<char> = plain.chars().filter(|c| c.is_alphanumeric()).collect();
    let end: String = letters[letters.len().saturating_sub(500)..]
        .iter()
        .collect();
    [
        "esctocancel",
        "entertoconfirm",
        "doyouwanttoproceed",
        "doyoutrust",
        "wouldyouliketorun",
        "wouldyouliketomake",
        "pressentertocontinue",
    ]
    .iter()
    .any(|m| end.contains(m))
}

/// Whether sending now could answer a question of the harness instead of the user.
fn waits_for_choice(id: &str, items: &[Value]) -> bool {
    let Some(state) = code_terminal::state_of(id) else {
        return false;
    };
    // a refused tool leaves "waiting" behind: only a call without its result still waits
    let pending = items.iter().any(|i| i["status"] == "run");
    (state == "waiting" && (pending || items.is_empty()))
        || (state != "done" && code_terminal::tail(id, 8192).is_some_and(|b| menu_on_screen(&b)))
}

/// The last thing the user asked in this session, commands left out.
pub fn last_request(ctx: &Ctx) -> Option<String> {
    let driver = ctx.driver.filter(|d| matches!(*d, "claude" | "codex"))?;
    let items = parse(driver, &tail_of(&ctx.file()?));
    items
        .iter()
        .rev()
        .filter(|i| i["kind"] == "user")
        .map(|i| string(i.get("text")))
        .find(|t| !t.starts_with('/'))
}

/// The discussion, unless it has not changed since `version`.
pub fn read(ctx: &Ctx, version: &str) -> Value {
    let Some(driver) = ctx.driver.filter(|d| matches!(*d, "claude" | "codex")) else {
        return json!({ "available": false, "why": UNREADABLE });
    };
    let file = ctx.file();
    let now = file
        .as_ref()
        .and_then(|f| std::fs::metadata(f).ok())
        .map_or(0, |m| m.len());
    let state = code_terminal::state_of(&ctx.id);
    let changed = version != now.to_string();
    // asked every second: the file is only read again when it grew, or to see what waits
    let items = file
        .filter(|_| changed || state.as_deref() == Some("waiting"))
        .map(|f| parse(driver, &tail_of(&f)))
        .unwrap_or_default();
    let choice = waits_for_choice(&ctx.id, &items);
    let mut out = json!({
        "available": true, "version": now.to_string(), "live": state.is_some(),
        "state": state.unwrap_or_default(), "choice": choice,
    });
    if changed {
        out["items"] = json!(items);
    }
    out
}

/// What a terminal receives for a pasted message: no control character that could end the paste early.
fn pasted(text: &str) -> String {
    let clean: String = text
        .replace("\r\n", "\n")
        .chars()
        .filter(|c| matches!(c, '\n' | '\t') || !c.is_control())
        .collect();
    format!("\x1b[200~{}\x1b[201~", clean.trim())
}

/// Types a message into the running harness, then Enter.
pub async fn send(ctx: &Ctx, text: &str) -> Result<(), &'static str> {
    if text.trim().is_empty() {
        return Err("Écris d'abord un message.");
    }
    let driver = ctx.driver.ok_or(UNREADABLE)?;
    let items = ctx
        .file()
        .map(|f| parse(driver, &tail_of(&f)))
        .unwrap_or_default();
    if waits_for_choice(&ctx.id, &items) {
        return Err(CHOICE);
    }
    let stopped = "L'outil de code de cette session est arrêté.";
    if code_terminal::write(&ctx.id, &pasted(text))
        .get("error")
        .is_some()
    {
        return Err(stopped);
    }
    // the harness has to take the paste before the key, or Enter joins the pasted text
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    // a question may have appeared meanwhile: Enter would answer it
    if code_terminal::state_of(&ctx.id).as_deref() == Some("waiting") {
        return Err(CHOICE);
    }
    if code_terminal::write(&ctx.id, "\r").get("error").is_some() {
        return Err(stopped);
    }
    Ok(())
}

// ---- the commands "/" offers ----

const CLAUDE_COMMANDS: [(&str, &str); 14] = [
    ("/clear", "Repartir d'une conversation vide"),
    (
        "/compact",
        "Résumer la conversation pour libérer de la place",
    ),
    ("/context", "Voir ce qui remplit le contexte"),
    ("/model", "Changer de modèle (se règle dans le terminal)"),
    (
        "/resume",
        "Reprendre une autre conversation (dans le terminal)",
    ),
    ("/init", "Écrire le fichier d'instructions du projet"),
    ("/memory", "Modifier la mémoire (dans le terminal)"),
    ("/permissions", "Gérer les permissions (dans le terminal)"),
    ("/agents", "Gérer les agents (dans le terminal)"),
    ("/mcp", "Gérer les connecteurs MCP (dans le terminal)"),
    ("/review", "Relire une PR"),
    ("/security-review", "Vérifier la sécurité des changements"),
    ("/cost", "Voir la consommation de la session"),
    ("/help", "Aide de l'outil de code (dans le terminal)"),
];

const CODEX_COMMANDS: [(&str, &str); 8] = [
    ("/new", "Repartir d'une conversation vide"),
    (
        "/compact",
        "Résumer la conversation pour libérer de la place",
    ),
    ("/model", "Changer de modèle (se règle dans le terminal)"),
    ("/approvals", "Gérer les permissions (dans le terminal)"),
    ("/init", "Écrire le fichier d'instructions du projet"),
    ("/review", "Vérifier les changements"),
    ("/diff", "Voir les changements"),
    ("/status", "Voir la consommation de la session"),
];

/// The markdown files of a folder of commands: `sub/name.md` is called `sub:name`.
fn command_files(dir: &Path, prefix: &str, depth: u8, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten().take(500) {
        let path = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if path.is_dir() && depth > 0 {
            command_files(&path, &format!("{prefix}{name}:"), depth - 1, out);
        } else if let Some(stem) = name.strip_suffix(".md") {
            out.push((format!("{prefix}{stem}"), path));
        }
    }
}

/// A command of the user's or the project's: its description is content, never translated.
fn own_command(name: &str, file: &Path, scope: &str) -> Option<Value> {
    let mut bytes = Vec::new();
    std::fs::File::open(file)
        .ok()?
        .take(16 * 1024)
        .read_to_end(&mut bytes)
        .ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let (meta, body) = frontmatter::parse(&text);
    let hidden = meta.get("user-invocable");
    if hidden == Some(&json!(false)) || hidden == Some(&json!("false")) {
        return None;
    }
    let mut about = string(meta.get("description"));
    if about.is_empty() {
        about = body
            .lines()
            .map(|l| l.trim_start_matches('#').trim())
            .find(|l| !l.is_empty())
            .unwrap_or("")
            .to_owned();
    }
    Some(json!({ "name": format!("/{name}"), "about": cut(&about, 160), "scope": scope }))
}

/// Built-in ones, then the project's and the user's commands and skills. Plugins are not listed.
pub fn commands(ctx: &Ctx) -> Vec<Value> {
    let built: &[(&str, &str)] = match ctx.driver {
        Some("claude") => &CLAUDE_COMMANDS,
        Some("codex") => &CODEX_COMMANDS,
        _ => &[],
    };
    let mut out: Vec<Value> = built
        .iter()
        .map(|(n, a)| json!({ "name": n, "about": a, "scope": "" }))
        .collect();
    match ctx.driver {
        Some("claude") => {
            let user = ctx.home_of("CLAUDE_CONFIG_DIR", ".claude");
            for (root, scope) in [
                (ctx.folder.join(".claude"), "projet"),
                (user, "utilisateur"),
            ] {
                let mut files = Vec::new();
                command_files(&root.join("commands"), "", 2, &mut files);
                for e in std::fs::read_dir(root.join("skills"))
                    .into_iter()
                    .flatten()
                    .flatten()
                {
                    let skill = e.path().join("SKILL.md");
                    if skill.is_file() {
                        files.push((e.file_name().to_string_lossy().into_owned(), skill));
                    }
                }
                files.sort();
                out.extend(files.iter().filter_map(|(n, f)| own_command(n, f, scope)));
            }
        }
        Some("codex") => {
            let mut files = Vec::new();
            let dir = ctx.home_of("CODEX_HOME", ".codex").join("prompts");
            command_files(&dir, "prompts:", 0, &mut files);
            files.sort();
            out.extend(
                files
                    .iter()
                    .filter_map(|(n, f)| own_command(n, f, "utilisateur")),
            );
        }
        _ => {}
    }
    // the same name twice (project and user): the first one is the one that runs
    let mut seen = std::collections::HashSet::new();
    out.retain(|c| seen.insert(string(c.get("name"))));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_claude_session() {
        let lines = [
            r#"{"type":"user","message":{"content":"<consignes-nemos>\nx\n</consignes-nemos>\n\nBonjour"}}"#,
            r#"{"type":"user","isMeta":true,"message":{"content":"caché"}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Salut"},{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls\nrm"}}]}}"#,
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","is_error":true}]}}"#,
            r#"{"type":"user","message":{"content":"<command-message>clear</command-message>\n<command-name>/clear</command-name>\n<command-args></command-args>"}}"#,
            "pas du json",
        ]
        .join("\n");
        let items = parse("claude", &lines);
        assert_eq!(items.len(), 4);
        assert_eq!(items[0]["text"], "Bonjour");
        assert_eq!(items[1]["text"], "Salut");
        assert_eq!(items[2]["detail"], "ls");
        assert_eq!(items[2]["status"], "error");
        assert_eq!(items[3]["text"], "/clear");
    }

    #[test]
    fn reads_a_codex_session() {
        let lines = [
            r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context>x"}]}}"#,
            r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Teste"}]}}"#,
            r#"{"type":"response_item","payload":{"type":"function_call","name":"shell","call_id":"c","arguments":"{\"command\":[\"cargo\",\"test\"]}"}}"#,
        ]
        .join("\n");
        let items = parse("codex", &lines);
        assert_eq!(items.len(), 2);
        assert_eq!(items[1]["detail"], "cargo test");
        assert_eq!(items[1]["status"], "run");
    }

    #[test]
    fn keeps_what_a_tool_did() {
        let lines = [
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"a","name":"Bash","input":{"command":"ls\npwd"}},{"type":"tool_use","id":"b","name":"Edit","input":{"file_path":"/x/a.txt","old_string":"un","new_string":"deux"}},{"type":"tool_use","id":"c","name":"Write","input":{"file_path":"/x/b.txt","content":"neuf"}}]}}"#,
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"a","content":[{"type":"text","text":"a.txt\n"}]}]}}"#,
        ]
        .join("\n");
        let items = parse("claude", &lines);
        assert_eq!(items[0]["input"], "ls\npwd");
        assert_eq!(items[0]["output"], "a.txt");
        assert_eq!(items[1]["change"], json!({ "old": "un", "new": "deux" }));
        assert_eq!(items[1].get("input"), None);
        assert_eq!(items[2]["change"], json!({ "old": "", "new": "neuf" }));
        assert_eq!(output_of(Some(&json!(r#"{"output":"ok"}"#))), "ok");
    }

    #[test]
    fn sees_a_menu_and_cleans_a_paste() {
        let menu = "Do you want to proceed?\n❯ 1. Yes\n\x1b[2mEsc\x1b[1Cto\x1b[1Ccancel\x1b[0m";
        assert!(menu_on_screen(menu.as_bytes()));
        assert!(!menu_on_screen("Do you want me to go on?\n> ".as_bytes()));
        assert_eq!(pasted("a\x1b[201~\r\nb\x03"), "\x1b[200~a[201~\nb\x1b[201~");
    }
}
