// App Code terminals (#549): each session's harness runs in a real pseudo-terminal, shown by xterm.js
// in the page. Port of code-terminal.js, with one difference: the pseudo-terminal is opened directly
// by this crate (portable-pty), so there is no nemos-pty helper to build for three systems. What goes
// through a terminal stays in memory: it is never written to a file nor to a log.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};

use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use serde_json::{json, Value};

use crate::{chat::SpawnSpec, code_git, code_sessions};

/// The end of the display, kept to come back to a session.
pub const MAX_BUFFER: usize = 2 * 1024 * 1024;
const MAX_INPUT: usize = 1024 * 1024;
const MAX_ENDED: usize = 10;

/// The screen modes seen in the buffer, replayed before it when part of it was dropped.
#[derive(Default)]
struct Buf {
    data: Vec<u8>,
    /// Bytes dropped from the front, so offsets stay valid across a client reconnecting.
    base: u64,
    modes: Vec<(String, char)>,
}

impl Buf {
    fn total(&self) -> u64 {
        self.base + self.data.len() as u64
    }

    fn push(&mut self, bytes: &[u8]) {
        self.data.extend_from_slice(bytes);
        while self.data.len() > MAX_BUFFER {
            let cut = self.data.len() - MAX_BUFFER;
            let dropped: Vec<u8> = self.data.drain(..cut).collect();
            self.base += cut as u64;
            // what leaves the buffer may have switched a screen or an input mode on: it is replayed first
            let text = String::from_utf8_lossy(&dropped).to_string();
            let re = crate::regex_once::optional_regex(r"\x1b\[\?([\d;]+)([hl])").unwrap();
            for c in re.captures_iter(&text) {
                let flags = c[1].to_owned();
                let value = c[2].chars().next().unwrap_or('h');
                for n in flags.split(';') {
                    self.modes.retain(|(k, _)| k != n);
                    self.modes.push((n.to_owned(), value));
                }
            }
        }
    }

    /// The whole display: the modes first, then what is kept.
    fn replay(&self) -> Vec<u8> {
        let mut out = String::new();
        for (n, v) in &self.modes {
            out += &format!("\x1b[?{n}{v}");
        }
        let mut bytes = out.into_bytes();
        bytes.extend_from_slice(&self.data);
        bytes
    }

    /// What a page that already read up to `offset` has not seen yet.
    fn since(&self, offset: u64) -> Vec<u8> {
        let from = offset.max(self.base);
        let start = (from - self.base) as usize;
        self.data.get(start..).unwrap_or(&[]).to_vec()
    }
}

struct Terminal {
    state: String,
    sid: String,
    title: String,
    ended: bool,
    stopped: bool,
    cols: u16,
    rows: u16,
    /// The offset the one attached page already got.
    seen: u64,
    /// The harness of this terminal, and what it needs to be watched (code_sessions).
    driver: String,
    watch: code_sessions::Watch,
    mem: Arc<Mutex<Value>>,
    buf: Arc<Mutex<Buf>>,
    writer: Option<Box<dyn Write + Send>>,
    master: Option<Box<dyn MasterPty + Send>>,
    child: Option<Box<dyn Child + Send + Sync>>,
}

type Term = Arc<Mutex<Terminal>>;

fn terms() -> &'static Mutex<Option<HashMap<String, Term>>> {
    static T: Mutex<Option<HashMap<String, Term>>> = Mutex::new(None);
    &T
}

/// The token of a live harness's signals -> the session it runs in.
fn by_token() -> &'static Mutex<Option<HashMap<String, String>>> {
    static T: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
    &T
}

fn with_terms<R>(f: impl FnOnce(&mut HashMap<String, Term>) -> R) -> R {
    let mut g = terms().lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(HashMap::new))
}

/// The terminal of this port is always there: the pseudo-terminal is opened here, not by a helper.
pub fn available() -> bool {
    true
}

fn clamp(v: f64, min: u16, max: u16, def: u16) -> u16 {
    let n = v.round();
    if n > 0.0 {
        (n as u16).min(max).max(min)
    } else {
        def
    }
}

fn size_of(o: &Value) -> (u16, u16) {
    (
        clamp(
            o.get("cols").and_then(Value::as_f64).unwrap_or(0.0),
            20,
            500,
            100,
        ),
        clamp(
            o.get("rows").and_then(Value::as_f64).unwrap_or(0.0),
            5,
            200,
            30,
        ),
    )
}

fn get(id: &str) -> Option<Term> {
    with_terms(|m| m.get(id).cloned())
}

/// The program and its arguments, for a pseudo-terminal. It quotes each argument again, which breaks a
/// line written for cmd.exe: that line goes through a variable, that cmd.exe expands before it reads it.
fn command_of(spec: &SpawnSpec) -> CommandBuilder {
    let mut cmd = CommandBuilder::new(&spec.cmd);
    match spec.args.split_last() {
        Some((line, head)) if spec.verbatim => {
            cmd.args(head);
            cmd.arg("%NEMOS_LINE%");
            let bare = line.strip_prefix('"').and_then(|l| l.strip_suffix('"'));
            cmd.env("NEMOS_LINE", bare.unwrap_or(line));
        }
        _ => cmd.args(&spec.args),
    }
    cmd
}

/// Opens the terminal of a session and starts the harness inside it.
#[allow(clippy::too_many_arguments)]
pub fn open(
    id: &str,
    spec: &SpawnSpec,
    cwd: &str,
    env: &HashMap<String, String>,
    size: &Value,
    driver: &str,
    watch: code_sessions::Watch,
) -> Value {
    if is_live(id) {
        return json!({ "error": "Cette session est déjà ouverte." });
    }
    close(id);
    let (cols, rows) = size_of(size);
    let pty = native_pty_system();
    let Ok(pair) = pty.openpty(PtySize {
        rows,
        cols,
        pixel_width: 0,
        pixel_height: 0,
    }) else {
        return json!({ "error": "Impossible d'ouvrir le terminal." });
    };
    let mut cmd = command_of(spec);
    if !cwd.is_empty() {
        cmd.cwd(cwd);
    }
    for (k, v) in env {
        cmd.env(k, v);
    }
    let Ok(child) = pair.slave.spawn_command(cmd) else {
        return json!({ "error": "Impossible de lancer l'outil de code." });
    };
    drop(pair.slave);
    let Ok(reader) = pair.master.try_clone_reader() else {
        return json!({ "error": "Impossible d'ouvrir le terminal." });
    };
    let writer = pair.master.take_writer().ok();
    let buf = Arc::new(Mutex::new(Buf::default()));
    let term = Arc::new(Mutex::new(Terminal {
        state: "open".to_owned(),
        sid: watch.sid.clone(),
        title: String::new(),
        ended: false,
        stopped: false,
        cols,
        rows,
        seen: 0,
        driver: driver.to_owned(),
        watch: watch.clone(),
        mem: Arc::new(Mutex::new(json!({}))),
        buf: buf.clone(),
        writer,
        master: Some(pair.master),
        child: Some(child),
    }));
    with_terms(|m| {
        m.insert(id.to_owned(), term.clone());
    });
    if !watch.token.is_empty() {
        let mut g = by_token().lock().unwrap_or_else(|e| e.into_inner());
        g.get_or_insert_with(HashMap::new)
            .insert(watch.token.clone(), id.to_owned());
    }
    // the reader: whatever the harness shows, kept in memory only
    let reader_term = term.clone();
    let reader_id = id.to_owned();
    std::thread::spawn(move || {
        let mut reader = reader;
        let mut chunk = [0u8; 8192];
        loop {
            match reader.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    let buf = reader_term.lock().ok().map(|t| t.buf.clone());
                    if let Some(b) = buf {
                        if let Ok(mut b) = b.lock() {
                            b.push(&chunk[..n]);
                        }
                    }
                }
                Err(_) => break,
            }
        }
        end(&reader_term, &reader_id);
    });
    // the harness's own signals (its log, its files), when it has any
    if code_sessions::has_poll(driver) {
        let poll_term = term.clone();
        let id = id.to_owned();
        std::thread::spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_millis(1000));
            let ctx = {
                let Ok(g) = poll_term.lock() else {
                    break;
                };
                if g.ended {
                    break;
                }
                code_sessions::PollCtx {
                    driver: g.driver.clone(),
                    cwd: g.watch.cwd.clone(),
                    home_dir: g.watch.home_dir.clone(),
                    env: {
                        let mut e = g.watch.env.clone();
                        e.insert("HOME_DIR".to_owned(), g.watch.home_dir.clone());
                        e
                    },
                    sid: g.sid.clone(),
                    given_id: g.watch.id.clone(),
                    at_ms: g.watch.at_ms,
                    state: g.state.clone(),
                    live_sids: live_sids(&id),
                }
            };
            let mem = poll_term
                .lock()
                .ok()
                .map(|g| g.mem.clone())
                .unwrap_or_else(|| Arc::new(Mutex::new(json!({}))));
            let signal = {
                let mut m = mem.lock().unwrap_or_else(|e| e.into_inner());
                code_sessions::poll(&ctx, &mut m)
            };
            if let Some(s) = signal {
                if apply(&poll_term, &id, &s) {
                    begin_turn(&id);
                }
            }
        });
    }
    json!({ "ok": true })
}

/// Ends a terminal: the state a card shows, the tokens, and the cleanup.
fn end(term: &Term, id: &str) {
    let (remove_token, patch, final_state) = {
        let Ok(mut g) = term.lock() else {
            return;
        };
        if g.ended {
            return;
        }
        g.ended = true;
        if !g.stopped {
            g.state = "done".to_owned();
        }
        (
            g.watch.token.clone(),
            g.watch.patch.clone(),
            g.state.clone(),
        )
    };
    if !remove_token.is_empty() {
        let mut t = by_token().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(m) = t.as_mut() {
            m.remove(&remove_token);
        }
    }
    if let Some(patch) = patch {
        patch(id, json!({ "state": final_state }));
    }
    // ended terminals are dropped once there are too many, oldest first
    with_terms(|m| {
        let mut ended: Vec<(String, u64)> = m
            .iter()
            .filter(|(_, v)| v.lock().map(|g| g.ended).unwrap_or(false))
            .enumerate()
            .map(|(i, (k, _))| (k.clone(), i as u64))
            .collect();
        ended.sort_by_key(|(_, i)| *i);
        let over = ended.len().saturating_sub(MAX_ENDED);
        for (k, _) in ended.into_iter().take(over) {
            m.remove(&k);
        }
    });
}

/// The state a session's card shows, or nothing when its terminal is not live.
pub fn state_of(id: &str) -> Option<String> {
    let t = get(id)?;
    let g = t.lock().ok()?;
    if g.ended {
        return None;
    }
    Some(g.state.clone())
}

pub fn is_live(id: &str) -> bool {
    state_of(id).is_some()
}

pub fn live_sid(id: &str) -> String {
    get(id)
        .and_then(|t| t.lock().ok().map(|g| g.sid.clone()))
        .unwrap_or_default()
}

/// The session ids other live terminals hold (a signal must not be claimed twice).
fn live_sids(exclude: &str) -> Vec<String> {
    with_terms(|m| {
        m.iter()
            .filter(|(k, _)| k.as_str() != exclude)
            .filter_map(|(_, v)| {
                v.lock().ok().and_then(|g| {
                    if g.ended || g.sid.is_empty() {
                        None
                    } else {
                        Some(g.sid.clone())
                    }
                })
            })
            .collect()
    })
}

/// Applies what a harness says of itself: `{ state, sid, title, turn }`. Nothing here ever answers for the user.
/// True when a new request of the user begins.
fn apply(term: &Term, id: &str, s: &Value) -> bool {
    let (sid, title, state, patch, began) = {
        let Ok(mut g) = term.lock() else {
            return false;
        };
        if g.ended {
            return false;
        }
        let new_state = s.get("state").and_then(Value::as_str).unwrap_or("");
        // Claude Code tells it; for the others, work that starts without a question having been answered
        let began = match s.get("turn").and_then(Value::as_bool) {
            Some(turn) => turn,
            None => new_state == "running" && !matches!(g.state.as_str(), "running" | "waiting"),
        };
        let state = if !new_state.is_empty() && new_state != g.state {
            g.state = new_state.to_owned();
            new_state.to_owned()
        } else {
            String::new()
        };
        let sid = s
            .get("sid")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        if !sid.is_empty() {
            g.sid = sid.clone();
        }
        let title = s
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        if !title.is_empty() {
            g.title = title.clone();
        }
        (sid, title, state, g.watch.patch.clone(), began)
    };
    let Some(patch) = patch else {
        return false;
    };
    if !state.is_empty() {
        patch(
            id,
            json!({ "state": state, "updatedAt": code_sessions::now_ms() }),
        );
    }
    if !sid.is_empty() {
        patch(id, json!({ "sid": sid }));
    }
    if !title.is_empty() {
        patch(id, json!({ "title": title }));
    }
    began
}

/// Keeps the state of the folder at the start of a request, to show its changes and undo them (#738).
/// Reads the whole folder: never on a thread that serves the page.
pub fn begin_turn(id: &str) {
    let Some((cwd, patch)) = get(id).and_then(|t| {
        let g = t.lock().ok()?;
        Some((g.watch.cwd.clone(), g.watch.patch.clone()?))
    }) else {
        return;
    };
    let tree = code_git::root_of(std::path::Path::new(&cwd))
        .and_then(|root| code_git::snapshot(&root).ok())
        .unwrap_or_default();
    patch(id, json!({ "turn": tree, "redo": "" }));
}

/// A signal that did not come from the terminal's own reader (an OpenCode event, a hook).
pub fn signal(id: &str, s: &Value) {
    if let Some(term) = get(id) {
        if apply(&term, id, s) {
            let id = id.to_owned();
            std::thread::spawn(move || begin_turn(&id));
        }
    }
}

/// The current state of a live session, for a signal that depends on it.
pub fn state_of_live(id: &str) -> String {
    state_of(id).unwrap_or_default()
}

/// Called by the hooks of a harness: the token says which terminal it runs in. Returns whether it
/// was accepted (the answer itself is always empty, which decides nothing for the harness). It may block for
/// a moment: Claude Code waits for the answer, so its first change comes after the state that is kept.
pub fn hook(token: &str, name: &str, body: &Value) -> bool {
    let id = {
        let t = by_token().lock().unwrap_or_else(|e| e.into_inner());
        match t.as_ref().and_then(|m| m.get(token)) {
            Some(id) => id.clone(),
            None => return false,
        }
    };
    let Some(term) = get(&id) else {
        return false;
    };
    let (driver, state) = term
        .lock()
        .map(|g| (g.driver.clone(), g.state.clone()))
        .unwrap_or_default();
    if let Some(s) = code_sessions::hook(&driver, name, body, &state) {
        if apply(&term, &id, &s) {
            begin_turn(&id);
        }
    }
    true
}

/// The whole display, and the total length so far.
pub fn snapshot(id: &str) -> Option<(Vec<u8>, u64, bool)> {
    let t = get(id)?;
    let g = t.lock().ok()?;
    let b = g.buf.lock().ok()?;
    Some((b.replay(), b.total(), !g.ended))
}

/// Takes the whole display once, and marks how far the attached page got.
pub fn attach(id: &str) -> Option<(Vec<u8>, u64, bool, u64)> {
    let t = get(id)?;
    let mut g = t.lock().ok()?;
    let (replay, total) = {
        let b = g.buf.lock().ok()?;
        (b.replay(), b.total())
    };
    // how many bytes at the start are a replay this page may already have
    let fresh = total.saturating_sub(g.seen);
    let already = (replay.len() as u64).saturating_sub(fresh);
    g.seen = total;
    Some((replay, already, !g.ended, total))
}

/// The last bytes the harness showed, to look at its screen without copying the whole buffer.
pub fn tail(id: &str, max: usize) -> Option<Vec<u8>> {
    let t = get(id)?;
    let g = t.lock().ok()?;
    let b = g.buf.lock().ok()?;
    Some(b.data[b.data.len().saturating_sub(max)..].to_vec())
}

/// The bytes written since `offset`, the new offset, and whether the terminal is still live.
pub fn read_from(id: &str, offset: u64) -> Option<(Vec<u8>, u64, bool)> {
    let t = get(id)?;
    let g = t.lock().ok()?;
    let b = g.buf.lock().ok()?;
    Some((b.since(offset), b.total(), !g.ended))
}

pub fn write(id: &str, data: &str) -> Value {
    let Some(t) = get(id) else {
        return json!({ "error": "L'outil de code de cette session est arrêté." });
    };
    let bytes = data.as_bytes();
    if bytes.is_empty() {
        return json!({ "ok": true });
    }
    if bytes.len() > MAX_INPUT {
        return json!({ "error": "Texte trop long pour le terminal." });
    }
    let mut g = match t.lock() {
        Ok(g) => g,
        Err(_) => return json!({ "error": "L'outil de code de cette session est arrêté." }),
    };
    if g.ended {
        return json!({ "error": "L'outil de code de cette session est arrêté." });
    }
    let Some(w) = g.writer.as_mut() else {
        return json!({ "error": "L'outil de code de cette session est arrêté." });
    };
    let _ = w.write_all(bytes);
    let _ = w.flush();
    json!({ "ok": true })
}

pub fn resize(id: &str, size: &Value) -> Value {
    let Some(t) = get(id) else {
        return json!({ "error": "L'outil de code de cette session est arrêté." });
    };
    let (cols, rows) = size_of(size);
    let mut g = match t.lock() {
        Ok(g) => g,
        Err(_) => return json!({ "error": "L'outil de code de cette session est arrêté." }),
    };
    if g.ended {
        return json!({ "error": "L'outil de code de cette session est arrêté." });
    }
    g.cols = cols;
    g.rows = rows;
    if let Some(m) = g.master.as_ref() {
        let _ = m.resize(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        });
    }
    json!({ "ok": true })
}

/// Stops the harness and everything it started. The terminal stays readable (an error message is
/// worth keeping) until enough of them pile up.
pub fn close(id: &str) {
    let Some(t) = get(id) else {
        return;
    };
    let mut g = match t.lock() {
        Ok(g) => g,
        Err(_) => return,
    };
    if g.ended {
        return;
    }
    g.stopped = true;
    if let Some(c) = g.child.as_mut() {
        let _ = c.kill();
    }
    g.writer = None;
    g.master = None;
}

/// Forgets a session's terminal for good (the session itself is removed).
pub fn forget(id: &str) {
    close(id);
    with_terms(|m| {
        m.remove(id);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_the_terminal_size() {
        assert_eq!(size_of(&json!({ "cols": 10, "rows": 1000 })), (20, 200));
        assert_eq!(size_of(&json!({})), (100, 30));
        assert_eq!(size_of(&json!({ "cols": 120, "rows": 40 })), (120, 40));
    }

    /// What npm installs on Windows is a .cmd: it starts, and hands each argument on whole.
    #[cfg(windows)]
    #[test]
    fn starts_a_cmd_shim_in_the_terminal() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("un dossier");
        std::fs::create_dir_all(&folder).unwrap();
        let shim = folder.join("outil.cmd");
        std::fs::write(&shim, "@echo off\r\n>\"%~dp0vu.txt\" echo %*\r\n").unwrap();
        let args = ["deux mots".to_owned(), "(fin)".to_owned()];
        let env = std::env::vars().collect();
        let spec =
            crate::app_code::spawn_spec(&shim.to_string_lossy(), &args, "win32", &env).unwrap();
        let pair = native_pty_system().openpty(PtySize::default()).unwrap();
        // ConPTY waits for its output to be read before it lets the program go on
        let mut out = pair.master.try_clone_reader().unwrap();
        std::thread::spawn(move || std::io::copy(&mut out, &mut std::io::sink()));
        let mut child = pair.slave.spawn_command(command_of(&spec)).unwrap();
        let seen = folder.join("vu.txt");
        let read = || std::fs::read_to_string(&seen).unwrap_or_default();
        for _ in 0..100 {
            if read().ends_with('\n') {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let _ = child.kill();
        assert_eq!(read().trim(), "\"deux mots\" \"(fin)\"");
    }

    #[test]
    fn knows_nothing_of_an_unknown_session() {
        assert!(state_of("inconnu").is_none());
        assert!(snapshot("inconnu").is_none());
        assert!(write("inconnu", "x").get("error").is_some());
        assert!(!hook("inconnu", "Stop", &json!({})));
    }

    #[test]
    fn keeps_the_last_screen_modes_when_the_buffer_is_trimmed() {
        let mut b = Buf::default();
        b.push(b"\x1b[?25lhello");
        assert_eq!(b.replay(), b"\x1b[?25lhello");
        assert_eq!(b.since(6), b"hello");
        assert_eq!(b.total(), 11);
    }
}
