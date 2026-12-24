// The Claude subscription, spoken to the way Anthropic's Agent SDK does it (#574): the user's own
// Claude Code reads questions and writes answers as JSON lines on its standard streams. The SDK only
// exists for Python and TypeScript, and Nemos ships neither runtime, so its protocol is spoken here.
//
// One process answers one question, so two conversations never mix. The next process is started ahead,
// without a question, so the user does not wait for Claude Code to start.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout};
use tokio::task::JoinHandle;

use crate::attachments;
use crate::chat;
use crate::js::string;
use crate::providers::ProviderDef;

const ID: &str = "claude-sub";
/// A process started ahead weighs about 150 MB: given back when nobody asks anything.
const SPARE_TTL: Duration = Duration::from_secs(600);
/// Put after an "@" so that Claude Code does not take what follows for a file to read.
const JOINER: char = '\u{2060}';

/// No settings, no MCP server, no tool, no session kept on disk: only the conversation.
pub fn args(model: &str) -> Vec<String> {
    let mut args: Vec<String> = [
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--setting-sources",
        "",
        "--strict-mcp-config",
        "--permission-mode",
        "dontAsk",
        "--tools",
        "",
        "--no-session-persistence",
    ]
    .map(str::to_owned)
    .to_vec();
    if !model.is_empty() {
        args.extend(["--model".to_owned(), model.to_owned()]);
    }
    args
}

/// Claude Code replaces "@path" with the content of the file, even with no tool allowed: a mail or a
/// web page quoted in the conversation could make it send any file. E-mail addresses are not touched.
fn defuse(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut before = ' ';
    for c in text.chars() {
        out.push(c);
        if c == '@' && !before.is_alphanumeric() {
            out.push(JOINER);
        }
        before = c;
    }
    out
}

/// The two lines of a question: the orders, then the conversation with its photos and PDFs.
pub fn request(system: &str, history: &[Value]) -> String {
    // a plain string: Claude Code 2.1.x silently ignores a list here before it learned to read one
    let init = json!({
        "type": "control_request",
        "request_id": "init",
        "request": { "subtype": "initialize", "systemPrompt": system },
    });
    let text = |t: &str| json!({ "type": "text", "text": defuse(t) });
    let mut content: Vec<Value> = Vec::new();
    for m in history {
        for f in attachments::files_of(m) {
            let mime = string(f.get("mime"));
            let kind = if mime == "application/pdf" {
                "document"
            } else {
                "image"
            };
            content.push(json!({
                "type": kind,
                "source": { "type": "base64", "media_type": mime, "data": string(f.get("data")) },
            }));
        }
        let said = string(m.get("text")).trim().to_owned();
        if !said.is_empty() {
            let who = if m.get("role").and_then(Value::as_str) == Some("assistant") {
                "Assistant"
            } else {
                "Utilisateur"
            };
            content.push(text(&format!("{who} :\n{said}")));
        }
    }
    content.push(text("Réponds maintenant, en une seule réponse en clair : ton texte est donné tel quel à l'utilisateur."));
    let user = json!({
        "type": "user",
        "message": { "role": "user", "content": content },
        "parent_tool_use_id": null,
        "session_id": "",
    });
    format!("{init}\n{user}\n")
}

/// What a line says about the question: nothing yet, or its answer in the shape of `chat::chat`.
fn read_line(line: &str) -> Option<Value> {
    let m: Value = serde_json::from_str(line.trim()).ok()?;
    match m.get("type").and_then(Value::as_str) {
        Some("control_response") => {
            let r = m.get("response")?;
            (r.get("subtype").and_then(Value::as_str) == Some("error")).then(|| {
                json!({ "status": 0, "error": chat::cli_error(ID, "", &string(r.get("error"))) })
            })
        }
        Some("result") => {
            let r = chat::cli_parse(ID, line);
            let error = string(r.get("error"));
            let text = string(r.get("text")).replace(JOINER, "");
            if !error.is_empty() || text.is_empty() {
                return Some(json!({ "status": 0, "error": chat::cli_error(ID, "", &error) }));
            }
            let count = |k: &str| {
                m.get("usage")
                    .and_then(|u| u.get(k))
                    .and_then(Value::as_i64)
                    .unwrap_or(0)
            };
            let cached = count("cache_read_input_tokens");
            Some(json!({
                "status": 200,
                "text": text,
                "usage": {
                    "prompt": count("input_tokens") + count("cache_creation_input_tokens") + cached,
                    "out": count("output_tokens"),
                    "cached": cached,
                },
            }))
        }
        _ => None,
    }
}

/// A Claude Code waiting for its question. Dropped, it is killed and its folder removed.
struct Agent {
    model: String,
    child: Child,
    stdin: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
    stderr: JoinHandle<String>,
    dir: PathBuf,
}

impl Drop for Agent {
    fn drop(&mut self) {
        // elsewhere `kill_on_drop` is enough; here it would only end the cmd.exe around Claude Code
        #[cfg(windows)]
        chat::kill_tree(self.child.id().unwrap_or(0));
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Agent {
    /// `Err`: the message for the user.
    fn start(p: &ProviderDef, model: &str, env: &HashMap<String, String>) -> Result<Self, String> {
        let platform = crate::updater::platform();
        let spec = chat::cli_spawn_spec(p.command, &args(model), platform, env)
            .ok_or_else(|| chat::cli_missing(ID))?;
        let dir = chat::cli_dir();
        let failed = || {
            let _ = std::fs::remove_dir_all(&dir);
            format!("{} : impossible de lancer « {} ».", p.name, p.command)
        };
        let mut child = chat::cli_command(&spec, env, &dir)
            .kill_on_drop(true)
            .spawn()
            .map_err(|_| failed())?;
        let (Some(stdin), Some(stdout), Some(mut stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            return Err(failed());
        };
        Ok(Self {
            model: model.to_owned(),
            child,
            stdin,
            lines: BufReader::new(stdout).lines(),
            // read all along: a full pipe would block Claude Code
            stderr: tokio::spawn(async move {
                let mut bytes = Vec::new();
                let _ = stderr.read_to_end(&mut bytes).await;
                String::from_utf8_lossy(&bytes).into_owned()
            }),
            dir,
        })
    }

    fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// `None`: the process ended without a word about the question.
    async fn ask(&mut self, request: &str) -> Option<Value> {
        let Self { stdin, lines, .. } = self;
        let write = async {
            // a failed write means the process is gone: the reading sees its end
            let _ = stdin.write_all(request.as_bytes()).await;
            let _ = stdin.flush().await;
            std::future::pending::<std::convert::Infallible>().await
        };
        let read = async {
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some(answer) = read_line(&line) {
                    return Some(answer);
                }
            }
            None
        };
        // together: a process that writes before it has read everything would block both sides
        tokio::select! {
            answer = read => answer,
            never = write => match never {},
        }
    }

    /// Why it ended, from its error output.
    async fn last_words(&mut self) -> Value {
        let err = tokio::time::timeout(Duration::from_secs(1), &mut self.stderr).await;
        let err = err.ok().and_then(Result::ok).unwrap_or_default();
        json!({ "status": 0, "error": chat::cli_error(ID, &err, "") })
    }
}

/// The process started ahead, one at most.
#[derive(Default)]
struct Pool {
    spare: Mutex<Option<Agent>>,
}

impl Pool {
    fn swap(&self, agent: Option<Agent>) -> Option<Agent> {
        let mut spare = self.spare.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::replace(&mut *spare, agent)
    }

    /// The spare one if it is still alive and runs the right model.
    fn take(&self, model: &str) -> Option<Agent> {
        self.swap(None)
            .filter(|a| a.model == model)
            .and_then(|mut a| a.alive().then_some(a))
    }

    fn prepare(&'static self, p: &ProviderDef, model: &str, env: &HashMap<String, String>) {
        let Ok(agent) = Agent::start(p, model, env) else {
            return;
        };
        let pid = agent.child.id();
        drop(self.swap(Some(agent)));
        tokio::spawn(async move {
            tokio::time::sleep(SPARE_TTL).await;
            let old = {
                let mut spare = self.spare.lock().unwrap_or_else(|e| e.into_inner());
                spare.take_if(|a| a.child.id() == pid)
            };
            drop(old);
        });
    }

    async fn chat(
        &'static self,
        p: &ProviderDef,
        model: &str,
        system: &str,
        history: &[Value],
        timeout_ms: u64,
        env: &HashMap<String, String>,
    ) -> Value {
        let request = request(system, history);
        let answer = async {
            if let Some(mut agent) = self.take(model) {
                if let Some(answer) = agent.ask(&request).await {
                    return answer;
                }
                // it died while waiting (computer asleep, Claude Code updated): a new one is asked
            }
            match Agent::start(p, model, env) {
                Ok(mut agent) => match agent.ask(&request).await {
                    Some(answer) => answer,
                    None => agent.last_words().await,
                },
                Err(error) => json!({ "status": 0, "error": error }),
            }
        };
        let answer = tokio::time::timeout(Duration::from_millis(timeout_ms), answer)
            .await
            .unwrap_or_else(|_| {
                json!({
                    "status": 0,
                    "timedOut": true,
                    "error": format!("{} : délai dépassé ({} s).", p.name, timeout_ms / 1000),
                })
            });
        if answer["status"] == 200 {
            self.prepare(p, model, env);
        }
        answer
    }
}

/// The app closes without dropping the spare one: its empty folder stays behind. Removes the ones old
/// enough to belong to no process still running; a folder with something in it is left alone.
fn sweep(temp: &Path, older_than: Duration) {
    for entry in std::fs::read_dir(temp).into_iter().flatten().flatten() {
        let ours = entry
            .file_name()
            .to_string_lossy()
            .starts_with("nemos-cli-");
        let age = entry.metadata().and_then(|m| m.modified()).ok();
        if ours
            && age
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|t| t >= older_than)
        {
            let _ = std::fs::remove_dir(entry.path());
        }
    }
}

/// Asks the Claude subscription. Same answer as `chat::chat`.
pub async fn ask(
    p: &ProviderDef,
    model: &str,
    system: &str,
    history: &[Value],
    timeout_ms: u64,
) -> Value {
    static POOL: OnceLock<Pool> = OnceLock::new();
    let env: HashMap<String, String> = std::env::vars().collect();
    POOL.get_or_init(|| {
        sweep(&std::env::temp_dir(), Duration::from_secs(3600));
        Pool::default()
    })
    .chat(p, model, system, history, timeout_ms, &env)
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gives_claude_code_no_tool_and_no_settings() {
        let a = args("sonnet");
        let value = |flag: &str| a.iter().position(|x| x == flag).map(|i| a[i + 1].as_str());
        assert_eq!(value("--tools"), Some(""));
        assert_eq!(value("--setting-sources"), Some(""));
        assert_eq!(value("--input-format"), Some("stream-json"));
        assert_eq!(value("--model"), Some("sonnet"));
        assert!(!args("").contains(&"--model".to_owned()));
        // cmd.exe drops an argument it cannot quote
        assert!(a.iter().all(|x| chat::cli_arg(x).is_some()));
    }

    #[test]
    fn writes_the_orders_then_the_conversation() {
        let history = [
            json!({ "role": "user", "text": "Bonjour\nà toi" }),
            json!({ "role": "assistant", "text": "Salut" }),
            json!({ "role": "user", "text": "Regarde", "files": [
                { "name": "p.png", "mime": "image/png", "data": "UE5H" },
                { "name": "d.pdf", "mime": "application/pdf", "data": "UERG" },
            ] }),
        ];
        let sent = request("Tu es Nemos.", &history);
        let lines: Vec<Value> = sent
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["request"]["systemPrompt"], "Tu es Nemos.");
        let content = lines[1]["message"]["content"].as_array().unwrap();
        assert_eq!(content[0]["text"], "Utilisateur :\nBonjour\nà toi");
        assert_eq!(content[1]["text"], "Assistant :\nSalut");
        assert_eq!(content[2]["type"], "image");
        assert_eq!(content[2]["source"]["data"], "UE5H");
        assert_eq!(content[3]["type"], "document");
        assert_eq!(content[4]["text"], "Utilisateur :\nRegarde");
        assert_eq!(content.len(), 6);
    }

    #[test]
    fn keeps_a_quoted_path_from_being_read() {
        assert_eq!(defuse("lis @/etc/x"), "lis @\u{2060}/etc/x");
        assert_eq!(defuse("@\"/a b\""), "@\u{2060}\"/a b\"");
        assert_eq!(defuse("écris à a@b.fr"), "écris à a@b.fr");
        let r = read_line("{\"type\":\"result\",\"result\":\"lis @\u{2060}/etc/x\"}").unwrap();
        assert_eq!(r["text"], "lis @/etc/x");
    }

    #[test]
    fn reads_the_answer_and_the_failures() {
        assert!(read_line("un bandeau").is_none());
        assert!(read_line(r#"{"type":"assistant","message":{}}"#).is_none());
        assert!(
            read_line(r#"{"type":"control_response","response":{"subtype":"success"}}"#).is_none()
        );
        let r = read_line(r#"{"type":"result","is_error":false,"result":" Oui ","usage":{"input_tokens":3,"cache_creation_input_tokens":5,"cache_read_input_tokens":7,"output_tokens":2}}"#).unwrap();
        assert_eq!(r["status"], 200);
        assert_eq!(r["text"], "Oui");
        assert_eq!(r["usage"], json!({ "prompt": 15, "out": 2, "cached": 7 }));
        let r = read_line(
            r#"{"type":"result","is_error":true,"result":"You've hit your session limit"}"#,
        )
        .unwrap();
        assert_eq!(r["status"], 0);
        assert!(string(r.get("error")).contains("limite d'utilisation"));
        let r = read_line(
            r#"{"type":"control_response","response":{"subtype":"error","error":"refus"}}"#,
        )
        .unwrap();
        assert!(string(r.get("error")).contains("refus"));
    }

    // A fake Claude Code: each start is written to `starts`, and `body` answers.
    #[cfg(unix)]
    struct Fake {
        dir: PathBuf,
        env: HashMap<String, String>,
        pool: &'static Pool,
    }

    #[cfg(unix)]
    impl Fake {
        fn new(body: &str) -> Self {
            use std::os::unix::fs::PermissionsExt;
            let dir = chat::cli_dir();
            let file = dir.join("claude");
            let starts = dir.join("starts");
            let script = format!("#!/bin/sh\necho start >> '{}'\n{body}\n", starts.display());
            std::fs::write(&file, script).unwrap();
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
            let env = HashMap::from([("PATH".to_owned(), dir.to_string_lossy().into_owned())]);
            Self {
                dir,
                env,
                pool: Box::leak(Box::default()),
            }
        }

        async fn ask(&self, model: &str, timeout_ms: u64) -> Value {
            let p = crate::providers::get(ID).unwrap();
            let history = [json!({ "role": "user", "text": "Bonjour" })];
            self.pool
                .chat(p, model, "Tu es Nemos.", &history, timeout_ms, &self.env)
                .await
        }

        /// The processes started so far, once `n` of them have shown up.
        async fn starts(&self, n: usize) -> usize {
            let mut seen = 0;
            for _ in 0..100 {
                let text = std::fs::read_to_string(self.dir.join("starts")).unwrap_or_default();
                seen = text.lines().count();
                if seen >= n {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            seen
        }
    }

    #[cfg(unix)]
    impl Drop for Fake {
        fn drop(&mut self) {
            drop(self.pool.swap(None));
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[cfg(unix)]
    const ANSWERS: &str = r#"read -r init; read -r user
echo '{"type":"control_response","response":{"subtype":"success","request_id":"init"}}'
echo '{"type":"result","is_error":false,"result":"Salut"}'
read -r wait"#;

    #[cfg(unix)]
    #[tokio::test]
    async fn answers_with_the_process_started_ahead() {
        let fake = Fake::new(ANSWERS);
        assert_eq!(fake.ask("sonnet", 10_000).await["text"], "Salut");
        // the one that answered, and the next one, already waiting
        assert_eq!(fake.starts(2).await, 2);
        let waiting = fake.pool.spare.lock().unwrap().as_ref().unwrap().child.id();
        let mut spare = fake.pool.take("sonnet").unwrap();
        assert_eq!(spare.child.id(), waiting);
        let answer = spare.ask(&request("", &[])).await.unwrap();
        assert_eq!(answer["text"], "Salut");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn starts_another_one_when_the_spare_is_of_no_use() {
        let fake = Fake::new(ANSWERS);
        fake.ask("sonnet", 10_000).await;
        assert!(fake.pool.take("opus").is_none());
        fake.ask("sonnet", 10_000).await;
        // the waiting process dies: the question is still answered
        let pid = fake.pool.spare.lock().unwrap().as_ref().unwrap().child.id();
        chat::kill_tree(pid.unwrap());
        assert_eq!(fake.ask("sonnet", 10_000).await["text"], "Salut");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn says_why_there_is_no_answer() {
        let fake = Fake::new("read -r init; echo 'Please log in' >&2; exit 1");
        let r = fake.ask("sonnet", 10_000).await;
        assert_eq!(r["status"], 0);
        assert!(string(r.get("error")).contains("n'est pas connecté"));
        assert!(fake.pool.swap(None).is_none());

        let mut gone = Fake::new("");
        gone.env.insert("PATH".to_owned(), "/nulle-part".to_owned());
        let r = gone.ask("sonnet", 10_000).await;
        assert!(string(r.get("error")).contains("n'est pas installé"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn gives_up_after_the_delay() {
        let fake = Fake::new("while read -r line; do :; done");
        let r = fake.ask("sonnet", 300).await;
        assert_eq!(r["timedOut"], true);
        assert!(fake.pool.swap(None).is_none());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn reads_while_it_writes() {
        // more than a pipe holds, on both sides, before the question is read
        let fake = Fake::new(&format!(
            "/usr/bin/head -c 300000 /dev/zero | /usr/bin/tr '\\0' '\\n'\n{ANSWERS}"
        ));
        let p = crate::providers::get(ID).unwrap();
        let history = [json!({ "role": "user", "text": "a".repeat(1_000_000) })];
        let r = fake
            .pool
            .chat(p, "sonnet", "", &history, 10_000, &fake.env)
            .await;
        assert_eq!(r["text"], "Salut");
    }

    #[test]
    fn sweeps_the_folders_left_behind() {
        let temp = chat::cli_dir();
        for d in ["nemos-cli-1-a", "nemos-cli-2-b/full", "other"] {
            std::fs::create_dir_all(temp.join(d)).unwrap();
        }
        sweep(&temp, Duration::from_secs(3600));
        assert!(temp.join("nemos-cli-1-a").exists());
        sweep(&temp, Duration::ZERO);
        assert!(!temp.join("nemos-cli-1-a").exists());
        assert!(temp.join("nemos-cli-2-b/full").exists());
        assert!(temp.join("other").exists());
        let _ = std::fs::remove_dir_all(&temp);
    }
}
