// The user's own Telegram bot (#774): ask Nemos a question from the phone while the computer is on.
// Nemos fetches the messages itself (long polling), so no address of this computer is ever public. One person only,
// paired by a one-time code shown in Settings; anyone else gets no answer at all. A turn started here only reads
// (dialogue.rs `remote`). The token stays in MES_CLES.txt and never goes to the page nor to a log.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use serde_json::{json, Value};

use crate::js::string;
use crate::keys::{read_keys, remove_key, save_key};
use crate::{dialogue, meetings, sessions};

const KEY: &str = "TELEGRAM_BOT_TOKEN";
const CODE_MS: i64 = 10 * 60_000;
const MAX_TRIES: u32 = 5;
const POLL_S: u64 = 25;
/// Telegram refuses a message over 4096 UTF-16 units.
const MAX_PART: usize = 4000;

const ORDERS: &str = "\n\nTELEGRAM : l'utilisateur t'écrit depuis son téléphone, par Telegram. Réponds court, en texte simple, sans tableau ni titre. Tu peux chercher dans ses réunions, ses conversations et sur le web. Tu ne peux ni agir sur l'ordinateur, ni créer de document, ni lancer de minuteur, ni envoyer ou supprimer quoi que ce soit : s'il le demande, dis-lui de le faire depuis l'ordinateur.";
const HELP: &str = "Pose-moi une question, ou retrouve une réunion.\n/note suivi d'un texte : garder une idée dans tes notes\n/nouveau : repartir d'une conversation vierge";

/// A code waiting for its phone, and what went wrong last.
struct State {
    code: String,
    until: i64,
    tries: u32,
    error: &'static str,
}

static STATE: Mutex<State> = Mutex::new(State {
    code: String::new(),
    until: 0,
    tries: 0,
    error: "",
});

/// The listener in charge: an older one stops at its next message.
static TURN: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn file(data_dir: &Path) -> PathBuf {
    data_dir.join("telegram.json")
}

fn read(data_dir: &Path) -> Value {
    std::fs::read_to_string(file(data_dir))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}))
}

fn write(data_dir: &Path, v: &Value) -> bool {
    std::fs::write(file(data_dir), v.to_string()).is_ok()
}

fn token(data_dir: &Path) -> String {
    read_keys(data_dir).get(KEY).cloned().unwrap_or_default()
}

fn set_error(e: &'static str) {
    STATE.lock().unwrap().error = e;
}

/// One call to the Bot API: the result, or the HTTP code (0: no network). The address holds the token, so the error of
/// the client is never passed on.
async fn call(token: &str, method: &str, body: Value, seconds: u64) -> Result<Value, u16> {
    // NEMOS_TELEGRAM_API is for tests only
    let api = std::env::var("NEMOS_TELEGRAM_API")
        .unwrap_or_else(|_| "https://api.telegram.org".to_owned());
    let r = reqwest::Client::new()
        .post(format!("{api}/bot{token}/{method}"))
        .timeout(Duration::from_secs(seconds))
        .json(&body)
        .send()
        .await
        .map_err(|_| 0u16)?;
    let code = r.status().as_u16();
    let v: Value = r.json().await.map_err(|_| code)?;
    if v.get("ok") == Some(&json!(true)) {
        Ok(v.get("result").cloned().unwrap_or(Value::Null))
    } else {
        Err(code)
    }
}

/// What the page may see: never the token.
pub fn view(data_dir: &Path) -> Value {
    let c = read(data_dir);
    let s = STATE.lock().unwrap();
    let waiting = !s.code.is_empty() && s.until > now_ms();
    json!({
        "connected": !token(data_dir).is_empty(),
        "bot": string(c.get("bot")),
        "paired": c.get("chatId").is_some_and(Value::is_i64),
        "name": string(c.get("name")),
        "code": if waiting { json!(s.code) } else { Value::Null },
        "error": s.error,
    })
}

/// Checks the token with Telegram, keeps it, and shows a first code.
pub async fn connect(data_dir: &Path, raw: &str) -> Result<Value, String> {
    let t = raw.trim();
    let shape = regex::Regex::new(r"^\d{5,15}:[A-Za-z0-9_-]{30,60}$").unwrap();
    if !shape.is_match(t) {
        return Err("Ce jeton n'a pas la forme de ceux de @BotFather.".to_owned());
    }
    let me = match call(t, "getMe", json!({}), 15).await {
        Ok(v) => v,
        Err(0) => return Err("Telegram ne répond pas. Vérifie ta connexion.".to_owned()),
        Err(_) => return Err("Telegram refuse ce jeton.".to_owned()),
    };
    // another bot, another phone: the old pairing does not follow
    if !write(data_dir, &json!({ "bot": string(me.get("username")) })) {
        return Err("Impossible d'enregistrer.".to_owned());
    }
    save_key(data_dir, KEY, t)?;
    let v = new_code(data_dir);
    start(data_dir);
    Ok(v)
}

/// A one-time code to send to the bot. Asking for one does not cut the phone already paired.
pub fn new_code(data_dir: &Path) -> Value {
    const ABC: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789"; // no I, O, 0, 1
    let mut buf = [0u8; 8];
    // without randomness there is no code rather than a code anyone can guess
    let code = getrandom::getrandom(&mut buf)
        .map(|()| buf.iter().map(|b| ABC[*b as usize % 32] as char).collect())
        .unwrap_or_default();
    {
        let mut s = STATE.lock().unwrap();
        s.code = code;
        s.until = now_ms() + CODE_MS;
        s.tries = 0;
        s.error = "";
    }
    view(data_dir)
}

/// Forgets the bot, its token and the phone.
pub fn forget(data_dir: &Path) -> Result<(), String> {
    remove_key(data_dir, KEY)?;
    TURN.fetch_add(1, Ordering::SeqCst);
    let _ = std::fs::remove_file(file(data_dir));
    let mut s = STATE.lock().unwrap();
    s.code.clear();
    s.error = "";
    Ok(())
}

/// Listens to the bot, if there is one. Called when Nemos starts and when a bot is connected.
pub fn start(data_dir: &Path) {
    let mine = TURN.fetch_add(1, Ordering::SeqCst) + 1;
    let token = token(data_dir);
    if token.is_empty() {
        return;
    }
    let dir = data_dir.to_owned();
    tokio::spawn(async move { listen(&dir, &token, mine).await });
}

async fn listen(data_dir: &Path, token: &str, mine: u64) {
    let current = || TURN.load(Ordering::SeqCst) == mine;
    let (mut offset, mut wait) = (0i64, 5u64);
    while current() {
        let ask = json!({ "offset": offset, "timeout": POLL_S, "allowed_updates": ["message"] });
        let updates = match call(token, "getUpdates", ask, POLL_S + 15).await {
            Ok(v) => v,
            Err(code) => {
                if current() {
                    set_error(match code {
                        401 | 404 => "Telegram refuse ce jeton.",
                        409 => "Ce bot est déjà utilisé ailleurs.",
                        _ => "Telegram ne répond pas. Vérifie ta connexion.",
                    });
                }
                if code == 401 || code == 404 {
                    return;
                }
                tokio::time::sleep(Duration::from_secs(wait)).await;
                wait = (wait * 2).min(60);
                continue;
            }
        };
        wait = 5;
        if !current() {
            return;
        }
        set_error("");
        for u in updates.as_array().into_iter().flatten() {
            // moved on before the answer: a message that makes Nemos fail is not read again and again
            offset = offset.max(u["update_id"].as_i64().unwrap_or(0) + 1);
            if let Some(m) = u.get("message") {
                if !current() {
                    return;
                }
                receive(data_dir, token, m).await;
            }
        }
    }
}

async fn send(token: &str, chat: i64, text: &str) {
    for part in parts(text) {
        let body = json!({ "chat_id": chat, "text": part, "link_preview_options": { "is_disabled": true } });
        if call(token, "sendMessage", body, 20).await.is_err() {
            return;
        }
    }
}

/// Cuts a long answer, at a line break when there is one.
fn parts(text: &str) -> Vec<String> {
    let (mut out, mut part, mut size) = (Vec::new(), String::new(), 0);
    for line in text.split_inclusive('\n') {
        if size + line.encode_utf16().count() > MAX_PART && !part.trim().is_empty() {
            out.push(std::mem::take(&mut part));
            size = 0;
        }
        for c in line.chars() {
            if size + c.len_utf16() > MAX_PART {
                out.push(std::mem::take(&mut part));
                size = 0;
            }
            part.push(c);
            size += c.len_utf16();
        }
    }
    if !part.trim().is_empty() {
        out.push(part);
    }
    out
}

/// True when `text` is the code shown in Settings. Used once; a few wrong tries cancel it.
fn code_matches(text: &str) -> bool {
    let mut s = STATE.lock().unwrap();
    if s.code.is_empty() || s.until <= now_ms() {
        return false;
    }
    // the link of the page sends "/start CODE"
    let said = text.trim_start_matches("/start").trim().to_uppercase();
    if said.is_empty() {
        return false;
    }
    if said == s.code {
        s.code.clear();
        return true;
    }
    s.tries += 1;
    if s.tries >= MAX_TRIES {
        s.code.clear();
    }
    false
}

async fn receive(data_dir: &Path, token: &str, m: &Value) {
    let (Some(chat), Some(from)) = (m["chat"]["id"].as_i64(), m["from"]["id"].as_i64()) else {
        return;
    };
    // a group would show the answers to others
    if m["chat"]["type"] != json!("private") || m["from"]["is_bot"] == json!(true) {
        return;
    }
    let mut conf = read(data_dir);
    let text = string(m.get("text"));
    let text = text.trim();
    let known = conf["chatId"].as_i64() == Some(chat) && conf["userId"].as_i64() == Some(from);
    if code_matches(text) {
        conf["chatId"] = json!(chat);
        conf["userId"] = json!(from);
        let name: String = string(m["from"].get("first_name"))
            .chars()
            .take(60)
            .collect();
        conf["name"] = json!(name);
        conf["session"] = json!("");
        if write(data_dir, &conf) {
            send(token, chat, &format!("C'est relié. {HELP}")).await;
        }
        return;
    }
    if !known {
        return; // no answer: a stranger learns nothing, not even that Nemos is there
    }
    let (command, rest) = match text.split_once(char::is_whitespace) {
        Some((c, r)) => (c, r.trim()),
        None => (text, ""),
    };
    match command {
        "" => {
            send(
                token,
                chat,
                "Je ne lis que les messages écrits pour l'instant.",
            )
            .await;
        }
        "/start" | "/help" | "/aide" => send(token, chat, HELP).await,
        "/nouveau" | "/new" => {
            conf["session"] = json!("");
            write(data_dir, &conf);
            send(token, chat, "Nouvelle conversation.").await;
        }
        "/note" => {
            let said = if rest.is_empty() {
                "Écris ton idée après /note."
            } else if keep_note(data_dir, rest) {
                "C'est noté dans tes notes."
            } else {
                "Impossible d'enregistrer."
            };
            send(token, chat, said).await;
        }
        _ => ask(data_dir, token, chat, conf, text).await,
    }
}

fn keep_note(data_dir: &Path, text: &str) -> bool {
    let title: String = text.lines().next().unwrap_or("").chars().take(60).collect();
    let m = meetings::create(data_dir, &json!({ "title": title }));
    meetings::save(data_dir, &string(m.get("id")), &json!({ "notes": text }))
        .get("error")
        .is_none()
}

/// A question goes through the Dialogue, in a conversation the user finds again on the computer.
async fn ask(data_dir: &Path, token: &str, chat: i64, mut conf: Value, text: &str) {
    let mut session = string(conf.get("session"));
    let old = sessions::read_session(data_dir, &session).filter(|_| !session.is_empty());
    if old.is_none() {
        session = format!("telegram-{}", now_ms());
        conf["session"] = json!(session);
        write(data_dir, &conf);
    }
    let mut history: Vec<Value> = old
        .as_ref()
        .and_then(|o| o["messages"].as_array())
        .into_iter()
        .flatten()
        .map(|m| json!({ "role": m["role"], "text": m["text"] }))
        .collect();
    history.push(json!({ "role": "user", "text": text }));
    let turn = dialogue::Turn {
        user_text: text.to_owned(),
        session_id: session.clone(),
        overlay: ORDERS.to_owned(),
        remote: true,
        ..Default::default()
    };
    // "typing…" lasts five seconds on the phone
    let typing = async {
        loop {
            let _ = call(
                token,
                "sendChatAction",
                json!({ "chat_id": chat, "action": "typing" }),
                10,
            )
            .await;
            tokio::time::sleep(Duration::from_millis(4500)).await;
        }
    };
    let r = tokio::select! {
        r = dialogue::answer(data_dir, &history, &turn) => r,
        () = typing => return,
    };
    let error = string(r.get("error"));
    if !error.is_empty() {
        send(token, chat, &error).await;
        return;
    }
    let mut said = string(r.get("text"));
    // the choices of a clarifying question are buttons on the computer
    for o in r["ask"]["options"].as_array().into_iter().flatten() {
        said += &format!(
            "\n- {}",
            o.as_str()
                .map_or_else(|| string(o.get("label")), str::to_owned)
        );
    }
    if r.get("heldBack").is_some() {
        said += "\n\nPour cette action, demande-la-moi depuis l'ordinateur.";
    }
    sessions::log_assistant_turn(
        data_dir,
        &session,
        text,
        &said,
        &string(r.get("via")),
        "",
        r.get("cites").unwrap_or(&Value::Null),
    );
    send(token, chat, &said).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The code is shared by the whole process.
    static ONE: Mutex<()> = Mutex::new(());

    #[test]
    fn a_long_answer_is_cut_under_the_limit() {
        assert_eq!(parts("bonjour"), ["bonjour"]);
        assert!(parts(" \n").is_empty());
        let text = format!("{}\n{}", "a".repeat(3000), "😀".repeat(3000));
        let p = parts(&text);
        assert_eq!(p.concat(), text);
        assert!(p.iter().all(|x| x.encode_utf16().count() <= MAX_PART));
    }

    #[test]
    fn a_code_works_once_and_dies_after_wrong_tries() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let d = tempfile::tempdir().unwrap();
        let code = string(new_code(d.path()).get("code"));
        assert_eq!(code.len(), 8);
        assert!(!code_matches("bonjour"));
        assert!(code_matches(&format!("/start {}", code.to_lowercase())));
        assert!(!code_matches(&code));

        let code = string(new_code(d.path()).get("code"));
        for _ in 0..MAX_TRIES {
            assert!(!code_matches("AAAAAAAA"));
        }
        assert!(!code_matches(&code));
        assert!(!code_matches("")); // no code waiting never means "anyone"
    }

    #[tokio::test]
    async fn only_the_paired_phone_is_heard() {
        let d = tempfile::tempdir().unwrap();
        let conf = json!({ "chatId": 7, "userId": 7, "session": "" });
        write(d.path(), &conf);
        let message = |id: i64, kind: &str, text: &str| json!({ "chat": { "id": id, "type": kind }, "from": { "id": id }, "text": text });
        let notes = || meetings::list(d.path()).as_array().map_or(0, Vec::len);
        for m in [
            message(8, "private", "/note volé"),
            message(7, "group", "/note volé"),
        ] {
            receive(d.path(), "0:x", &m).await;
            assert_eq!(notes(), 0);
        }
        assert!(keep_note(d.path(), "Une idée\nla suite"));
        assert_eq!(notes(), 1);
    }

    #[test]
    fn the_page_never_gets_the_token() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let d = tempfile::tempdir().unwrap();
        save_key(d.path(), KEY, "12345:secret").unwrap();
        let v = view(d.path());
        assert_eq!(v["connected"], true);
        assert_eq!(v["paired"], false);
        assert!(!v.to_string().contains("secret"));
    }
}
