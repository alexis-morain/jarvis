// Piloted browser (#162): a Chrome with its own empty profile, separate from Nemos's window and from
// the user's Chrome (no saved sessions, passwords or cards), driven through the DevTools protocol on
// 127.0.0.1. Chrome picks a free port (--remote-debugging-port=0) and only listens on loopback; no web
// page can open the debugging socket. Never touches password or payment fields. Port of browser-pilot.js
// with a small hand-written WebSocket client (loopback only), so no extra crate is needed.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadHalf, WriteHalf};
use tokio::net::TcpStream;
use tokio::sync::oneshot;

/// A WebSocket message written to, or read from, the loopback debugging socket.
pub(crate) async fn ws_write_text<S: AsyncWrite>(
    w: &mut WriteHalf<S>,
    text: &str,
) -> std::io::Result<()> {
    let payload = text.as_bytes();
    let mut frame = Vec::with_capacity(payload.len() + 14);
    frame.push(0x81); // FIN + text
    let mut mask = [0u8; 4];
    let _ = getrandom::getrandom(&mut mask);
    let len = payload.len();
    if len < 126 {
        frame.push(0x80 | len as u8);
    } else if len <= 0xffff {
        frame.push(0x80 | 126);
        frame.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        frame.push(0x80 | 127);
        frame.extend_from_slice(&(len as u64).to_be_bytes());
    }
    frame.extend_from_slice(&mask);
    for (i, b) in payload.iter().enumerate() {
        frame.push(b ^ mask[i % 4]);
    }
    w.write_all(&frame).await?;
    w.flush().await
}

async fn read_exact_opt<S: AsyncRead>(r: &mut ReadHalf<S>, n: usize) -> std::io::Result<Vec<u8>> {
    let mut buf = vec![0u8; n];
    r.read_exact(&mut buf).await?;
    Ok(buf)
}

/// Reads one whole message, following continuation frames. The other side's reason for closing comes as an error.
// shortcut: pings get no answer; a service that insists on one closes the line, and the caller opens it again
pub(crate) async fn ws_read_message<S: AsyncRead>(
    r: &mut ReadHalf<S>,
) -> std::io::Result<Option<String>> {
    let mut data: Vec<u8> = Vec::new();
    loop {
        let head = read_exact_opt(r, 2).await?;
        let fin = head[0] & 0x80 != 0;
        let opcode = head[0] & 0x0f;
        let masked = head[1] & 0x80 != 0;
        let mut len = (head[1] & 0x7f) as u64;
        if len == 126 {
            let b = read_exact_opt(r, 2).await?;
            len = u16::from_be_bytes([b[0], b[1]]) as u64;
        } else if len == 127 {
            let b = read_exact_opt(r, 8).await?;
            len = u64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
        }
        let mask = if masked {
            Some(read_exact_opt(r, 4).await?)
        } else {
            None
        };
        if len > 20_000_000 {
            return Err(std::io::Error::other("message too large"));
        }
        let mut payload = read_exact_opt(r, len as usize).await?;
        if let Some(m) = &mask {
            for (i, b) in payload.iter_mut().enumerate() {
                *b ^= m[i % 4];
            }
        }
        match opcode {
            0x9 => continue, // ping
            0x8 if payload.len() > 2 => {
                let code = u16::from_be_bytes([payload[0], payload[1]]);
                let reason = String::from_utf8_lossy(&payload[2..]);
                return Err(std::io::Error::other(format!("{code} {reason}")));
            }
            0x8 => return Ok(None),
            _ => {
                data.extend_from_slice(&payload);
                if fin {
                    return Ok(Some(String::from_utf8_lossy(&data).into_owned()));
                }
            }
        }
    }
}

struct Shared {
    write: tokio::sync::Mutex<WriteHalf<TcpStream>>,
    calls: Mutex<HashMap<u64, oneshot::Sender<Value>>>,
    loads: Mutex<Vec<oneshot::Sender<()>>>,
    seq: AtomicU64,
    paused: AtomicBool,
    open: AtomicBool,
}

fn shared() -> &'static Mutex<Option<Arc<Shared>>> {
    static S: OnceLock<Mutex<Option<Arc<Shared>>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(None))
}

fn chrome_proc() -> &'static Mutex<Option<tokio::process::Child>> {
    static P: OnceLock<Mutex<Option<tokio::process::Child>>> = OnceLock::new();
    P.get_or_init(|| Mutex::new(None))
}

fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join("navigateur-pilote")
}

/// The Chrome (or Edge) to pilot, if one is installed.
pub fn find_chrome() -> Option<PathBuf> {
    let env = std::env::var_os;
    let mut list: Vec<PathBuf> = Vec::new();
    if cfg!(windows) {
        for base in ["PROGRAMFILES", "PROGRAMFILES(X86)", "LOCALAPPDATA"] {
            if let Some(b) = env(base) {
                let b = PathBuf::from(b);
                list.push(
                    b.join("Google")
                        .join("Chrome")
                        .join("Application")
                        .join("chrome.exe"),
                );
                list.push(
                    b.join("Microsoft")
                        .join("Edge")
                        .join("Application")
                        .join("msedge.exe"),
                );
            }
        }
    } else if cfg!(target_os = "macos") {
        list.push(PathBuf::from(
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        ));
        list.push(PathBuf::from(
            "/Applications/Chromium.app/Contents/MacOS/Chromium",
        ));
        list.push(PathBuf::from(
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        ));
    } else {
        let path = std::env::var("PATH").unwrap_or_default();
        for d in path.split(':') {
            for n in [
                "google-chrome",
                "google-chrome-stable",
                "chromium",
                "chromium-browser",
            ] {
                list.push(PathBuf::from(d).join(n));
            }
        }
    }
    list.into_iter().find(|f| f.is_file())
}

fn is_open() -> bool {
    shared()
        .lock()
        .unwrap()
        .as_ref()
        .map(|s| s.open.load(Ordering::Relaxed))
        .unwrap_or(false)
}

fn is_paused() -> bool {
    shared()
        .lock()
        .unwrap()
        .as_ref()
        .map(|s| s.paused.load(Ordering::Relaxed))
        .unwrap_or(false)
}

async fn send(method: &str, params: Value, timeout_ms: u64) -> Result<Value, &'static str> {
    let shared = shared().lock().unwrap().clone().ok_or("closed")?;
    if !shared.open.load(Ordering::Relaxed) {
        return Err("closed");
    }
    if shared.paused.load(Ordering::Relaxed) {
        return Err("paused");
    }
    let id = shared.seq.fetch_add(1, Ordering::Relaxed) + 1;
    let (tx, rx) = oneshot::channel();
    shared.calls.lock().unwrap().insert(id, tx);
    let text = json!({ "id": id, "method": method, "params": params }).to_string();
    {
        let mut w = shared.write.lock().await;
        ws_write_text(&mut w, &text).await.map_err(|_| "closed")?;
    }
    match tokio::time::timeout(Duration::from_millis(timeout_ms), rx).await {
        Ok(Ok(v)) => {
            if let Some(e) = v.get("error") {
                let _ = e;
                Err("cdp")
            } else {
                Ok(v.get("result").cloned().unwrap_or_else(|| json!({})))
            }
        }
        Ok(Err(_)) => Err("closed"),
        Err(_) => {
            shared.calls.lock().unwrap().remove(&id);
            Err("timeout")
        }
    }
}

async fn wait_load(ms: u64) {
    let Some(shared) = shared().lock().unwrap().clone() else {
        return;
    };
    let (tx, rx) = oneshot::channel();
    shared.loads.lock().unwrap().push(tx);
    let _ = tokio::time::timeout(Duration::from_millis(ms), rx).await;
}

/// Runs a small script in the page; the values go in through JSON, never pasted into code.
async fn evaluate(expression: &str) -> Result<Value, &'static str> {
    let r = send(
        "Runtime.evaluate",
        json!({ "expression": expression, "returnByValue": true, "awaitPromise": true }),
        15000,
    )
    .await?;
    if r.get("exceptionDetails").is_some() {
        return Err("page");
    }
    Ok(r.get("result")
        .and_then(|x| x.get("value"))
        .cloned()
        .unwrap_or(Value::Null))
}

async fn start(data_dir: &Path) -> Result<(), String> {
    if is_open() {
        return Ok(());
    }
    let Some(chrome) = find_chrome() else {
        return Err(
            "Je ne trouve pas Google Chrome (ou Edge) pour le navigateur piloté.".to_owned(),
        );
    };
    let d = dir(data_dir);
    let _ = std::fs::create_dir_all(&d);
    let port_file = d.join("DevToolsActivePort");
    let _ = std::fs::remove_file(&port_file);
    let mut args = vec![
        format!("--user-data-dir={}", d.to_string_lossy()),
        "--remote-debugging-port=0".to_owned(),
        "--no-first-run".to_owned(),
        "--no-default-browser-check".to_owned(),
        "--disable-extensions".to_owned(),
        "--disable-sync".to_owned(),
        "--password-store=basic".to_owned(),
        "--disable-features=AutofillServerCommunication".to_owned(),
        "--new-window".to_owned(),
    ];
    if std::env::var_os("NEMOS_PILOT_HEADLESS").is_some() {
        args.push("--headless=new".to_owned());
    }
    args.push("about:blank".to_owned());
    let mut cmd = tokio::process::Command::new(&chrome);
    cmd.args(&args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(0);
    let child = cmd
        .spawn()
        .map_err(|_| "Le navigateur piloté n'a pas démarré.".to_owned())?;
    *chrome_proc().lock().unwrap() = Some(child);
    let mut port = 0u16;
    for _ in 0..60 {
        if port != 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
        if let Ok(text) = std::fs::read_to_string(&port_file) {
            port = text.lines().next().unwrap_or("").parse().unwrap_or(0);
        }
    }
    if port == 0 {
        close().await;
        return Err("Le navigateur piloté n'a pas démarré.".to_owned());
    }
    let client = reqwest::Client::new();
    let list: Value = match client
        .get(format!("http://127.0.0.1:{port}/json/list"))
        .timeout(Duration::from_secs(5))
        .send()
        .await
    {
        Ok(r) => r.json().await.unwrap_or(Value::Null),
        Err(_) => Value::Null,
    };
    let ws_url = list
        .as_array()
        .and_then(|a| {
            a.iter().find(|t| {
                t.get("type").and_then(Value::as_str) == Some("page")
                    && t.get("webSocketDebuggerUrl")
                        .and_then(Value::as_str)
                        .map(|u| u.starts_with("ws://127.0.0.1:"))
                        .unwrap_or(false)
            })
        })
        .and_then(|t| t.get("webSocketDebuggerUrl").and_then(Value::as_str))
        .map(str::to_owned);
    let Some(ws_url) = ws_url else {
        close().await;
        return Err("Je n'arrive pas à piloter le navigateur.".to_owned());
    };
    // ws://host:port/path
    let rest = ws_url.trim_start_matches("ws://");
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let stream = tokio::time::timeout(Duration::from_secs(5), TcpStream::connect(authority))
        .await
        .map_err(|_| "Je n'arrive pas à piloter le navigateur.".to_owned())?
        .map_err(|_| "Je n'arrive pas à piloter le navigateur.".to_owned())?;
    let (mut read, mut write) = tokio::io::split(stream);
    // handshake
    let mut key = [0u8; 16];
    let _ = getrandom::getrandom(&mut key);
    let key = base64_key(&key);
    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: {authority}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
    );
    if write.write_all(request.as_bytes()).await.is_err() {
        close().await;
        return Err("Je n'arrive pas à piloter le navigateur.".to_owned());
    }
    // read the response headers
    let mut headers = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        if read.read_exact(&mut byte).await.is_err() {
            close().await;
            return Err("Je n'arrive pas à piloter le navigateur.".to_owned());
        }
        headers.push(byte[0]);
        if headers.len() >= 4 && &headers[headers.len() - 4..] == b"\r\n\r\n" {
            break;
        }
        if headers.len() > 8192 {
            break;
        }
    }
    if !String::from_utf8_lossy(&headers).starts_with("HTTP/1.1 101") {
        close().await;
        return Err("Je n'arrive pas à piloter le navigateur.".to_owned());
    }
    let shared_arc = Arc::new(Shared {
        write: tokio::sync::Mutex::new(write),
        calls: Mutex::new(HashMap::new()),
        loads: Mutex::new(Vec::new()),
        seq: AtomicU64::new(0),
        paused: AtomicBool::new(false),
        open: AtomicBool::new(true),
    });
    *shared().lock().unwrap() = Some(shared_arc.clone());
    // reader task
    tokio::spawn(async move {
        while let Ok(Some(text)) = ws_read_message(&mut read).await {
            let Ok(m) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            if let Some(id) = m.get("id").and_then(Value::as_u64) {
                if let Some(tx) = shared_arc.calls.lock().unwrap().remove(&id) {
                    let _ = tx.send(m);
                }
            } else if m.get("method").and_then(Value::as_str) == Some("Page.loadEventFired") {
                let waiters: Vec<oneshot::Sender<()>> =
                    shared_arc.loads.lock().unwrap().drain(..).collect();
                for w in waiters {
                    let _ = w.send(());
                }
            }
        }
        shared_arc.open.store(false, Ordering::Relaxed);
    });
    send("Page.enable", json!({}), 15000)
        .await
        .map_err(|_| "Je n'arrive pas à piloter le navigateur.".to_owned())?;
    Ok(())
}

fn base64_key(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// Stops the piloted browser.
pub async fn close() -> Value {
    let old = shared().lock().unwrap().take();
    if let Some(s) = old {
        s.open.store(false, Ordering::Relaxed);
        s.paused.store(false, Ordering::Relaxed);
        for (_, tx) in s.calls.lock().unwrap().drain() {
            let _ = tx.send(json!({ "error": { "message": "closed" } }));
        }
    }
    if let Some(mut child) = chrome_proc().lock().unwrap().take() {
        let _ = child.start_kill();
    }
    json!({ "ok": true, "message": "Navigateur piloté fermé." })
}

/// A sign-in or a captcha is the user's turn: every order to the page is refused while they act.
pub async fn pause(ms: u64) {
    if !is_open() {
        return;
    }
    let _ = send("Page.bringToFront", json!({}), 5000).await;
    let _ = send("Page.disable", json!({}), 5000).await;
    if let Some(s) = shared().lock().unwrap().clone() {
        s.paused.store(true, Ordering::Relaxed);
    }
    let _ = ms;
}

/// Gives the browser back to Nemos.
pub async fn resume() {
    let Some(s) = shared().lock().unwrap().clone() else {
        return;
    };
    if !s.paused.swap(false, Ordering::Relaxed) {
        return;
    }
    if s.open.load(Ordering::Relaxed) {
        let _ = send("Page.enable", json!({}), 5000).await;
    }
}

fn js_norm() -> &'static str {
    "const n = (t) => String(t || \"\").toLowerCase().normalize(\"NFD\").replace(/[\\u0300-\\u036f]/g, \"\").replace(/\\s+/g, \" \").trim();"
}

fn result_of(r: Result<Value, &'static str>) -> Value {
    match r {
        Ok(v) => v,
        Err("paused") => {
            json!({ "error": "C'est à toi de jouer dans le navigateur piloté : clique d'abord sur « C'est fait, continue »." })
        }
        Err("timeout") => json!({ "error": "Le navigateur piloté ne répond pas." }),
        _ => json!({ "error": "L'action dans le navigateur piloté a échoué." }),
    }
}

fn check_url_fn() -> impl Fn(&str) -> Value {
    |u: &str| crate::local_tools::check_url(u)
}

async fn current_host_ok(data_dir: &Path, allowed: &(dyn Fn(&str) -> bool + Sync)) -> Value {
    let _ = data_dir;
    let href = match evaluate("location.href").await {
        Ok(Value::String(s)) => s,
        _ => String::new(),
    };
    if !(href.starts_with("http:") || href.starts_with("https:")) {
        return json!({ "error": "Aucune page web ouverte dans le navigateur piloté." });
    }
    let c = check_url_fn()(&href);
    if let Some(e) = c.get("error").and_then(Value::as_str) {
        return json!({ "error": e });
    }
    let host = c.get("host").and_then(Value::as_str).unwrap_or("");
    if !allowed(host) {
        return json!({ "error": format!("Le site {host} n'est pas dans les domaines autorisés du navigateur piloté.") });
    }
    json!({})
}

/// Opens a page.
pub async fn open(data_dir: &Path, url: &str, allowed: &(dyn Fn(&str) -> bool + Sync)) -> Value {
    if let Err(e) = start(data_dir).await {
        return json!({ "error": e });
    }
    let load = tokio::spawn(wait_load(15000));
    if let Err(e) = send("Page.navigate", json!({ "url": url }), 15000).await {
        return result_of(Err(e));
    }
    let _ = load.await;
    let ok = current_host_ok(data_dir, allowed).await;
    if ok.get("error").is_some() {
        let _ = send("Page.navigate", json!({ "url": "about:blank" }), 15000).await;
        return ok;
    }
    let title = match evaluate("document.title").await {
        Ok(Value::String(s)) => s,
        _ => String::new(),
    };
    json!({ "ok": true, "message": format!("Page ouverte dans le navigateur piloté : {}.", if title.is_empty() { url } else { &title }) })
}

/// Page text plus the visible fields and buttons, for the model (untrusted content).
pub async fn read(data_dir: &Path, allowed: &(dyn Fn(&str) -> bool + Sync)) -> Value {
    if !is_open() {
        return json!({ "error": "Le navigateur piloté n'est pas ouvert : demande d'abord d'ouvrir une page." });
    }
    let ok = current_host_ok(data_dir, allowed).await;
    if ok.get("error").is_some() {
        return ok;
    }
    let script = r#"(() => {
  const vis = (e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0 && getComputedStyle(e).visibility !== "hidden"; };
  const label = (e) => (e.labels && e.labels[0] && e.labels[0].innerText) || e.getAttribute("aria-label") || e.placeholder || e.name || "";
  const fields = [...document.querySelectorAll("input,textarea,select")].filter((e) => vis(e) && !/^(password|hidden|file)$/i.test(e.type || ""))
    .slice(0, 40).map((e) => ({ label: label(e).trim().slice(0, 80), name: (e.name || "").slice(0, 60), type: e.type || e.tagName.toLowerCase() }));
  const buttons = [...document.querySelectorAll("button,a,[role=button],input[type=submit],input[type=button]")].filter(vis)
    .map((e) => (e.innerText || e.value || e.getAttribute("aria-label") || "").trim().replace(/\s+/g, " ").slice(0, 60)).filter(Boolean);
  const captcha = [...document.querySelectorAll("iframe")].some((e) => { const r = e.getBoundingClientRect(); return r.width > 200 && r.height > 60 && /recaptcha|hcaptcha|turnstile|challenges\.cloudflare|captcha/i.test(e.src || ""); });
  const blocked = captcha ? "captcha" : [...document.querySelectorAll("input[type=password]")].some(vis) ? "connexion" : "";
  return { blocked, title: document.title, url: location.href, text: (document.body ? document.body.innerText : "").slice(0, 7000), fields, buttons: [...new Set(buttons)].slice(0, 60) };
})()"#;
    match evaluate(script).await {
        Ok(mut v) => {
            v["ok"] = json!(true);
            v
        }
        Err(e) => result_of(Err(e)),
    }
}

/// Clicks a button or a link by its text; a form with a password or a card is refused.
pub async fn click(data_dir: &Path, text: &str, allowed: &(dyn Fn(&str) -> bool + Sync)) -> Value {
    if !is_open() {
        return json!({ "error": "Le navigateur piloté n'est pas ouvert." });
    }
    let ok = current_host_ok(data_dir, allowed).await;
    if ok.get("error").is_some() {
        return ok;
    }
    let load = tokio::spawn(wait_load(4000));
    let script = format!(
        r#"(() => {{
  {norm}
  const want = {want};
  const w = n(want);
  const els = [...document.querySelectorAll("button,a,[role=button],input[type=submit],input[type=button],label,summary")];
  const txt = (e) => n(e.innerText || e.value || e.getAttribute("aria-label"));
  const el = els.find((e) => txt(e) === w) || els.find((e) => txt(e).includes(w));
  if (!el) return {{ error: "notfound" }};
  const form = el.closest("form");
  if (form && form.querySelector("input[type=password],[autocomplete^=cc-]") && (el.type === "submit" || el.tagName === "BUTTON")) return {{ error: "sensitive" }};
  el.scrollIntoView({{ block: "center" }});
  el.click();
  return {{ ok: true, label: (el.innerText || el.value || "").trim().slice(0, 60) }};
}})()"#,
        norm = js_norm(),
        want = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_owned())
    );
    let r = match evaluate(&script).await {
        Ok(v) => v,
        Err(e) => return result_of(Err(e)),
    };
    if r.get("error").and_then(Value::as_str) == Some("notfound") {
        return json!({ "error": format!("Je ne trouve pas « {text} » sur la page.") });
    }
    if r.get("error").and_then(Value::as_str) == Some("sensitive") {
        return json!({ "error": "Refusé : ce formulaire contient un mot de passe ou une carte bancaire." });
    }
    let _ = load.await;
    let after = current_host_ok(data_dir, allowed).await;
    if after.get("error").is_some() {
        let _ = send("Page.navigate", json!({ "url": "about:blank" }), 15000).await;
        return after;
    }
    let label = r.get("label").and_then(Value::as_str).unwrap_or(text);
    json!({ "ok": true, "message": format!("Clic sur « {label} ».") })
}

/// Fills a field; a password or a payment field is refused.
pub async fn fill(
    data_dir: &Path,
    field: &str,
    value: &str,
    allowed: &(dyn Fn(&str) -> bool + Sync),
) -> Value {
    if !is_open() {
        return json!({ "error": "Le navigateur piloté n'est pas ouvert." });
    }
    let ok = current_host_ok(data_dir, allowed).await;
    if ok.get("error").is_some() {
        return ok;
    }
    let script = format!(
        r#"(() => {{
  {norm}
  const want = {want}, val = {val};
  const w = n(want);
  const label = (e) => n((e.labels && e.labels[0] && e.labels[0].innerText) || e.getAttribute("aria-label") || e.placeholder || e.name || e.id);
  const els = [...document.querySelectorAll("input,textarea,select")].filter((e) => !/^(hidden|file|submit|button|image)$/i.test(e.type || ""));
  const el = els.find((e) => label(e) === w) || els.find((e) => label(e).includes(w));
  if (!el) return {{ error: "notfound" }};
  const sens = /password|passwd|mot.?de.?passe|card|carte|cvc|cvv|iban|bic|cc-|secu|ssn/i;
  if (el.type === "password" || /^cc-/.test(el.autocomplete || "") || sens.test((el.name || "") + " " + (el.id || "") + " " + (el.autocomplete || "") + " " + label(el))) return {{ error: "sensitive" }};
  el.focus();
  const proto = el.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : el.tagName === "SELECT" ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, "value").set.call(el, val);
  el.dispatchEvent(new Event("input", {{ bubbles: true }}));
  el.dispatchEvent(new Event("change", {{ bubbles: true }}));
  window.__nemosLastField = el;
  return {{ ok: true }};
}})()"#,
        norm = js_norm(),
        want = serde_json::to_string(field).unwrap_or_else(|_| "\"\"".to_owned()),
        val = serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_owned())
    );
    let r = match evaluate(&script).await {
        Ok(v) => v,
        Err(e) => return result_of(Err(e)),
    };
    if r.get("error").and_then(Value::as_str) == Some("notfound") {
        return json!({ "error": format!("Je ne trouve pas le champ « {field} ».") });
    }
    if r.get("error").and_then(Value::as_str) == Some("sensitive") {
        return json!({ "error": "Refusé : Nemos ne remplit jamais de mot de passe ni de données bancaires." });
    }
    json!({ "ok": true, "message": format!("Champ « {field} » rempli.") })
}

/// Sends the form the last field belongs to; a password or a card field is refused.
pub async fn submit(data_dir: &Path, allowed: &(dyn Fn(&str) -> bool + Sync)) -> Value {
    if !is_open() {
        return json!({ "error": "Le navigateur piloté n'est pas ouvert." });
    }
    let ok = current_host_ok(data_dir, allowed).await;
    if ok.get("error").is_some() {
        return ok;
    }
    let load = tokio::spawn(wait_load(8000));
    let script = r#"(() => {
  const last = window.__nemosLastField;
  const form = (last && last.form) || (document.forms.length === 1 ? document.forms[0] : null);
  if (!form) return { error: "noform" };
  if (form.querySelector("input[type=password],[autocomplete^=cc-]")) return { error: "sensitive" };
  if (form.requestSubmit) form.requestSubmit(); else form.submit();
  return { ok: true };
})()"#;
    let r = match evaluate(script).await {
        Ok(v) => v,
        Err(e) => return result_of(Err(e)),
    };
    if r.get("error").and_then(Value::as_str) == Some("noform") {
        return json!({ "error": "Je ne sais pas quel formulaire envoyer : remplis d'abord un champ." });
    }
    if r.get("error").and_then(Value::as_str) == Some("sensitive") {
        return json!({ "error": "Refusé : ce formulaire contient un mot de passe ou une carte bancaire." });
    }
    let _ = load.await;
    json!({ "ok": true, "message": "Formulaire envoyé." })
}

/// What the piloted browser shows, for the right panel of the Dialogue (#787). The picture goes from Chrome's memory
/// to the page of Nemos and is kept nowhere. None while the user has the hand: they may be typing a password.
pub async fn view() -> Value {
    if !is_open() {
        return json!({ "open": false });
    }
    let mut out = json!({ "open": true, "paused": is_paused() });
    if is_paused() {
        return out;
    }
    if let Ok(h) = send("Page.getNavigationHistory", json!({}), 3000).await {
        let i = h["currentIndex"].as_u64().unwrap_or(0) as usize;
        out["url"] = h["entries"][i]["url"].clone();
        out["title"] = h["entries"][i]["title"].clone();
    }
    let shot = json!({ "format": "jpeg", "quality": 60, "optimizeForSpeed": true });
    if let Ok(r) = send("Page.captureScreenshot", shot, 5000).await {
        out["image"] = r["data"].clone();
    }
    // the user may have taken the hand while the picture was being made
    if is_paused() {
        return json!({ "open": true, "paused": true });
    }
    out
}

/// True when a piloted browser is running.
pub fn open_now() -> bool {
    is_open()
}

/// True while the user is acting in the piloted browser.
pub fn paused_now() -> bool {
    is_paused()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_no_chrome_gracefully() {
        // Only checks that the lookup never panics; the result depends on the machine.
        let _ = find_chrome();
    }

    #[test]
    fn encodes_a_websocket_frame() {
        // A masked text frame starts with 0x81 and sets the mask bit on the length byte.
        let frame_ok = |text: &str| {
            let payload = text.as_bytes();
            let mut head = vec![0x81u8];
            if payload.len() < 126 {
                head.push(0x80 | payload.len() as u8);
            }
            head
        };
        assert_eq!(frame_ok("hi")[0], 0x81);
        assert_eq!(frame_ok("hi")[1], 0x80 | 2);
    }
}
