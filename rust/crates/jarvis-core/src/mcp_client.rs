// Minimal MCP client (mcp-client.js), Rust: stdio (a spawned command, one JSON-RPC message per line)
// and streamable HTTP (JSON-RPC POSTs, answered in JSON or as a short event stream). Only what Jarvis
// needs: initialize, tools/list, tools/call. The server's own requests are refused, except ping.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::oneshot;

/// The protocol version Jarvis announces.
pub const PROTOCOL: &str = "2025-06-18";

#[derive(Debug, Clone)]
pub struct McpError {
    pub message: String,
    pub code: String,
}

impl McpError {
    pub fn new(message: impl Into<String>, code: &str) -> Self {
        Self {
            message: message.into(),
            code: code.to_owned(),
        }
    }
}

fn truncate(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// Windows: npx, uvx… are .cmd scripts that only start through the shell, so every argument is quoted
/// for cmd.exe.
#[cfg(windows)]
fn win_quote(a: &str) -> String {
    let simple = !a.is_empty()
        && a.chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-.:\\/=@+,".contains(c));
    if simple {
        a.to_owned()
    } else {
        format!("\"{}\"", a.replace('"', "\"\""))
    }
}

fn spawn_command(command: &str, args: &[String]) -> tokio::process::Command {
    #[cfg(windows)]
    {
        let mut parts = vec![win_quote(command)];
        parts.extend(args.iter().map(|a| win_quote(a)));
        let line = parts.join(" ");
        let mut c = tokio::process::Command::new("cmd");
        c.arg("/C").arg(line);
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        c
    }
    #[cfg(not(windows))]
    {
        let mut c = tokio::process::Command::new(command);
        c.args(args);
        c
    }
}

pub struct StdioClient {
    stdin: Arc<tokio::sync::Mutex<Option<tokio::process::ChildStdin>>>,
    child: Option<tokio::process::Child>,
    pending: Pending,
    closed: Arc<Mutex<bool>>,
    seq: Arc<Mutex<u64>>,
    info: Value,
}

/// The in-flight requests, waiting for the server's answer.
type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, McpError>>>>>;

impl StdioClient {
    /// Starts the command and its reader task; `connect` then does the JSON-RPC handshake.
    pub fn start(
        command: &str,
        args: &[String],
        env: &[(String, String)],
    ) -> Result<Self, McpError> {
        let mut cmd = spawn_command(command, args);
        cmd.stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        for (k, v) in env {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().map_err(|_| {
            McpError::new(
                format!("Impossible de lancer la commande « {command} »."),
                "spawn",
            )
        })?;
        let stdin = child.stdin.take();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let pending: Pending = Arc::new(Mutex::new(HashMap::new()));
        let closed = Arc::new(Mutex::new(false));
        let stdin = Arc::new(tokio::sync::Mutex::new(stdin));

        if let Some(out) = stdout {
            let stdin2 = stdin.clone();
            let pending2 = pending.clone();
            let closed2 = closed.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(out).lines();
                let mut buf_len = 0usize;
                while let Ok(Some(line)) = lines.next_line().await {
                    buf_len += line.len();
                    if buf_len > 20_000_000 {
                        break;
                    }
                    let line = line.trim();
                    if line.is_empty() {
                        continue;
                    }
                    let Ok(msg) = serde_json::from_str::<Value>(line) else {
                        continue; // servers sometimes print logs on stdout
                    };
                    let has_id = msg.get("id").map(|v| !v.is_null()).unwrap_or(false);
                    if msg.get("method").is_some() && has_id {
                        // a request from the server
                        let reply = if msg.get("method").and_then(Value::as_str) == Some("ping") {
                            json!({ "jsonrpc": "2.0", "id": msg["id"], "result": {} })
                        } else {
                            json!({ "jsonrpc": "2.0", "id": msg["id"], "error": { "code": -32601, "message": "Method not supported" } })
                        };
                        let mut guard = stdin2.lock().await;
                        if let Some(si) = guard.as_mut() {
                            let _ = si.write_all((reply.to_string() + "\n").as_bytes()).await;
                            let _ = si.flush().await;
                        }
                        continue;
                    }
                    let Some(id) = msg.get("id").and_then(Value::as_u64) else {
                        continue; // notification
                    };
                    let sender = pending2.lock().unwrap().remove(&id);
                    if let Some(s) = sender {
                        if let Some(err) = msg.get("error") {
                            let m = err
                                .get("message")
                                .and_then(Value::as_str)
                                .map(str::to_owned)
                                .unwrap_or_else(|| {
                                    err.get("code").map(|c| c.to_string()).unwrap_or_default()
                                });
                            let _ = s.send(Err(McpError::new(
                                format!(
                                    "Le serveur MCP a répondu une erreur : {}",
                                    truncate(&m, 300)
                                ),
                                "rpc",
                            )));
                        } else {
                            let _ =
                                s.send(Ok(msg.get("result").cloned().unwrap_or_else(|| json!({}))));
                        }
                    }
                }
                *closed2.lock().unwrap() = true;
                let mut p = pending2.lock().unwrap();
                for (_, s) in p.drain() {
                    let _ = s.send(Err(McpError::new("Le serveur MCP s'est arrêté.", "closed")));
                }
            });
        }
        if let Some(err) = stderr {
            tokio::spawn(async move {
                // kept short, for the error message only (it may contain secrets: never logged)
                let _ = read_tail(err).await;
            });
        }
        Ok(Self {
            stdin,
            child: Some(child),
            pending,
            closed,
            seq: Arc::new(Mutex::new(0)),
            info: json!({}),
        })
    }

    async fn write(&self, obj: &Value) {
        let mut guard = self.stdin.lock().await;
        if let Some(si) = guard.as_mut() {
            let _ = si.write_all((obj.to_string() + "\n").as_bytes()).await;
            let _ = si.flush().await;
        }
    }

    pub async fn request(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, McpError> {
        if *self.closed.lock().unwrap() {
            return Err(McpError::new("Le serveur MCP est arrêté.", "closed"));
        }
        let id = {
            let mut s = self.seq.lock().unwrap();
            *s += 1;
            *s
        };
        let (tx, rx) = oneshot::channel();
        self.pending.lock().unwrap().insert(id, tx);
        self.write(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
            .await;
        match tokio::time::timeout(timeout, rx).await {
            Ok(Ok(res)) => res,
            Ok(Err(_)) => Err(McpError::new("Le serveur MCP est arrêté.", "closed")),
            Err(_) => {
                self.pending.lock().unwrap().remove(&id);
                Err(McpError::new(
                    "Le serveur MCP met trop de temps à répondre.",
                    "timeout",
                ))
            }
        }
    }

    pub async fn notify(&self, method: &str) {
        self.write(&json!({ "jsonrpc": "2.0", "method": method }))
            .await;
    }

    pub async fn connect(&mut self) -> Result<Value, McpError> {
        let r = self
            .request(
                "initialize",
                json!({ "protocolVersion": PROTOCOL, "capabilities": {}, "clientInfo": { "name": "jarvis", "version": "1" } }),
                Duration::from_secs(30),
            )
            .await?;
        self.info = r.get("serverInfo").cloned().unwrap_or_else(|| json!({}));
        self.notify("notifications/initialized").await;
        Ok(r)
    }

    pub fn info(&self) -> &Value {
        &self.info
    }

    pub fn close(&mut self) {
        *self.closed.lock().unwrap() = true;
        if let Some(mut child) = self.child.take() {
            let _ = child.start_kill();
        }
    }
}

async fn read_tail(stderr: tokio::process::ChildStderr) -> String {
    let mut lines = BufReader::new(stderr).lines();
    let mut tail = String::new();
    while let Ok(Some(line)) = lines.next_line().await {
        tail.push_str(&line);
        tail.push('\n');
        if tail.len() > 2000 {
            tail = tail
                .chars()
                .rev()
                .take(2000)
                .collect::<String>()
                .chars()
                .rev()
                .collect();
        }
    }
    tail
}

pub struct HttpClient {
    url: String,
    headers: Vec<(String, String)>,
    session: String,
    version: String,
    seq: u64,
    info: Value,
    client: reqwest::Client,
}

impl HttpClient {
    pub fn new(url: &str, headers: &[(String, String)], timeout: Duration) -> Self {
        let client = reqwest::Client::builder()
            .timeout(timeout)
            .build()
            .unwrap_or_default();
        Self {
            url: url.to_owned(),
            headers: headers.to_vec(),
            session: String::new(),
            version: String::new(),
            seq: 0,
            info: json!({}),
            client,
        }
    }

    async fn post(&self, body: &Value, timeout: Duration) -> Result<reqwest::Response, McpError> {
        let mut req = self
            .client
            .post(&self.url)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream")
            .json(body)
            .timeout(timeout);
        for (k, v) in &self.headers {
            req = req.header(k, v);
        }
        if !self.session.is_empty() {
            req = req.header("Mcp-Session-Id", &self.session);
        }
        if !self.version.is_empty() {
            req = req.header("MCP-Protocol-Version", &self.version);
        }
        req.send().await.map_err(|e| {
            if e.is_timeout() {
                McpError::new("Le serveur MCP met trop de temps à répondre.", "timeout")
            } else {
                McpError::new(
                    "Impossible de joindre le serveur MCP (vérifie l'adresse et ta connexion).",
                    "network",
                )
            }
        })
    }

    pub async fn request(
        &mut self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, McpError> {
        self.seq += 1;
        let id = self.seq;
        let body = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        let res = self.post(&body, timeout).await?;
        if let Some(sid) = res
            .headers()
            .get("mcp-session-id")
            .and_then(|v| v.to_str().ok())
        {
            self.session = sid.to_owned();
        }
        let status = res.status();
        if status.as_u16() == 401 || status.as_u16() == 403 {
            return Err(McpError::new(
                format!(
                    "Le serveur MCP refuse l'accès ({}) : vérifie l'en-tête d'authentification.",
                    status.as_u16()
                ),
                "auth",
            ));
        }
        if !status.is_success() {
            return Err(McpError::new(
                format!("Le serveur MCP répond une erreur {}.", status.as_u16()),
                "http",
            ));
        }
        let content_type = res
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_owned();
        let text = res.text().await.unwrap_or_default();
        let mut msg: Option<Value> = None;
        if content_type.contains("text/event-stream") {
            for block in text.split("\n\n").flat_map(|b| b.split("\r\n\r\n")) {
                let data: String = block
                    .split('\n')
                    .filter(|l| l.starts_with("data:"))
                    .map(|l| l[5..].strip_prefix(' ').unwrap_or(&l[5..]).to_owned())
                    .collect::<Vec<_>>()
                    .join("\n");
                if data.is_empty() {
                    continue;
                }
                if let Ok(m) = serde_json::from_str::<Value>(&data) {
                    if m.get("id").and_then(Value::as_u64) == Some(id) {
                        msg = Some(m);
                        break;
                    }
                }
            }
        } else {
            if let Ok(m) = serde_json::from_str::<Value>(&text) {
                msg = if let Some(arr) = m.as_array() {
                    arr.iter()
                        .find(|x| x.get("id").and_then(Value::as_u64) == Some(id))
                        .cloned()
                } else {
                    Some(m)
                };
            }
        }
        let Some(msg) = msg else {
            return Err(McpError::new("Réponse illisible du serveur MCP.", "parse"));
        };
        if let Some(err) = msg.get("error") {
            let m = err
                .get("message")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| err.get("code").map(|c| c.to_string()).unwrap_or_default());
            return Err(McpError::new(
                format!(
                    "Le serveur MCP a répondu une erreur : {}",
                    truncate(&m, 300)
                ),
                "rpc",
            ));
        }
        Ok(msg.get("result").cloned().unwrap_or_else(|| json!({})))
    }

    pub async fn notify(&mut self, method: &str) {
        let _ = self
            .post(
                &json!({ "jsonrpc": "2.0", "method": method }),
                Duration::from_secs(10),
            )
            .await;
    }

    pub async fn connect(&mut self) -> Result<Value, McpError> {
        let r = self
            .request(
                "initialize",
                json!({ "protocolVersion": PROTOCOL, "capabilities": {}, "clientInfo": { "name": "jarvis", "version": "1" } }),
                Duration::from_secs(30),
            )
            .await?;
        self.version = r
            .get("protocolVersion")
            .and_then(Value::as_str)
            .unwrap_or(PROTOCOL)
            .to_owned();
        self.info = r.get("serverInfo").cloned().unwrap_or_else(|| json!({}));
        self.notify("notifications/initialized").await;
        Ok(r)
    }

    pub fn info(&self) -> &Value {
        &self.info
    }

    pub fn close(&mut self) {
        if self.session.is_empty() {
            return;
        }
        let url = self.url.clone();
        let headers = self.headers.clone();
        let session = std::mem::take(&mut self.session);
        let client = self.client.clone();
        tokio::spawn(async move {
            let mut req = client
                .delete(&url)
                .header("Mcp-Session-Id", session)
                .timeout(Duration::from_secs(3));
            for (k, v) in headers {
                req = req.header(k, v);
            }
            let _ = req.send().await;
        });
    }
}

/// Either transport, behind the same calls.
pub enum Client {
    Stdio(StdioClient),
    Http(HttpClient),
}

impl Client {
    pub fn info(&self) -> &Value {
        match self {
            Client::Stdio(c) => c.info(),
            Client::Http(c) => c.info(),
        }
    }

    pub async fn request(
        &mut self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, McpError> {
        match self {
            Client::Stdio(c) => c.request(method, params, timeout).await,
            Client::Http(c) => c.request(method, params, timeout).await,
        }
    }

    pub async fn connect(&mut self) -> Result<Value, McpError> {
        match self {
            Client::Stdio(c) => c.connect().await,
            Client::Http(c) => c.connect().await,
        }
    }

    pub fn close(&mut self) {
        match self {
            Client::Stdio(c) => c.close(),
            Client::Http(c) => c.close(),
        }
    }
}

/// Every page of tools/list.
pub async fn list_tools(client: &mut Client) -> Result<Vec<Value>, McpError> {
    let mut out = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..20 {
        let params = match &cursor {
            Some(c) => json!({ "cursor": c }),
            None => json!({}),
        };
        let r = client
            .request("tools/list", params, Duration::from_secs(30))
            .await?;
        if let Some(tools) = r.get("tools").and_then(Value::as_array) {
            for t in tools {
                if t.get("name").and_then(Value::as_str).is_some() {
                    out.push(t.clone());
                }
            }
        }
        match r.get("nextCursor").and_then(Value::as_str) {
            Some(c) if !c.is_empty() => cursor = Some(c.to_owned()),
            _ => break,
        }
    }
    Ok(out)
}

/// The text of a tools/call result: text parts, the text of embedded resources, a mark for the rest.
pub fn result_text(r: &Value) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(content) = r.get("content").and_then(Value::as_array) {
        for c in content {
            let Some(c) = c.as_object() else { continue };
            match c.get("type").and_then(Value::as_str).unwrap_or("") {
                "text" => parts.push(
                    c.get("text")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                ),
                "resource" => {
                    if let Some(res) = c.get("resource").and_then(Value::as_object) {
                        match res.get("text").and_then(Value::as_str) {
                            Some(t) => parts.push(t.to_owned()),
                            None => parts.push(format!(
                                "[ressource {}]",
                                res.get("uri").and_then(Value::as_str).unwrap_or("")
                            )),
                        }
                    }
                }
                "resource_link" => parts.push(format!(
                    "[lien {}]",
                    c.get("uri")
                        .or_else(|| c.get("name"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                )),
                "image" => parts.push("[image]".to_owned()),
                "audio" => parts.push("[audio]".to_owned()),
                _ => {}
            }
        }
    }
    if parts.is_empty() {
        if let Some(s) = r.get("structuredContent") {
            if !s.is_null() {
                parts.push(s.to_string());
            }
        }
    }
    parts.join("\n").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> String {
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../test/fixtures/fake-mcp.js"
        )
        .to_owned()
    }

    #[tokio::test]
    async fn talks_to_a_fake_stdio_server() {
        let mut c = match StdioClient::start(
            "node",
            &[fixture()],
            &[("FAKE_SECRET".to_owned(), "s3cret".to_owned())],
        ) {
            Ok(c) => c,
            Err(e) => panic!("{}", e.message),
        };
        c.connect().await.unwrap();
        assert_eq!(c.info()["name"], "fake");
        let tools = list_tools(&mut Client::Stdio(c)).await.unwrap();
        // two pages: echo (page 1), get_secret (page 2)
        let names: Vec<&str> = tools
            .iter()
            .map(|t| t.get("name").and_then(Value::as_str).unwrap_or(""))
            .collect();
        assert!(names.contains(&"echo"), "{names:?}");
        assert!(names.contains(&"get_secret"), "{names:?}");
    }

    #[tokio::test]
    async fn calls_a_tool_and_answers_a_server_ping() {
        let mut c = StdioClient::start("node", &[fixture()], &[]).unwrap();
        c.connect().await.unwrap();
        let mut client = Client::Stdio(c);
        let r = client
            .request(
                "tools/call",
                json!({ "name": "echo", "arguments": { "text": "bonjour" } }),
                Duration::from_secs(30),
            )
            .await
            .unwrap();
        assert_eq!(result_text(&r), "echo: bonjour");
    }

    #[tokio::test]
    async fn refuses_an_unknown_command() {
        let e = StdioClient::start("jarvis-no-such-command-xyz", &[], &[]);
        // spawning may succeed with cmd on Windows; connecting then fails
        if let Ok(mut c) = e {
            assert!(c.connect().await.is_err());
        }
    }
}
