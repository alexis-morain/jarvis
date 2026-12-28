// Focus mode: a timed work session, its steps and the summary. The AI writes the steps and the
// summary when it answers; without it the fallback steps and the plain summary are used. Port of
// focus.js. The desktop host reads the state every second (nemos-tauri, focus.rs).

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use regex::Regex;
use serde_json::{json, Value};

use crate::safe_file::{self, NOT_SAVED};

pub const DEFAULT_DISTRACTIONS: &str = "YouTube, Instagram, Facebook, TikTok, X, Twitter, Netflix, Reddit, Twitch, Prime Video, Disney+";

const TASK_MAX: usize = 2000;
const STEPS_MAX: usize = 12;

fn file(data_dir: &Path) -> PathBuf {
    data_dir.join("focus.json")
}

fn load(data_dir: &Path) -> Value {
    try_load(data_dir).unwrap_or_else(|_| defaults())
}

fn defaults() -> Value {
    json!({ "distractions": DEFAULT_DISTRACTIONS, "history": [] })
}

fn try_load(data_dir: &Path) -> std::io::Result<Value> {
    let found = safe_file::read_json(&file(data_dir), Value::is_object)?;
    Ok(found.value().unwrap_or_else(defaults))
}

/// Changes focus.json, one change at a time.
fn change(data_dir: &Path, edit: impl FnOnce(&mut Value)) -> Result<(), String> {
    static WRITING: Mutex<()> = Mutex::new(());
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    try_load(data_dir)
        .and_then(|mut d| {
            edit(&mut d);
            safe_file::write_json(&file(data_dir), &d, Value::is_object)
        })
        .map_err(|e| {
            eprintln!("[Nemos] Focus : enregistrement impossible ({e})");
            NOT_SAVED.to_owned()
        })
}

/// The running session is also in memory: it goes on when the file can't be written.
fn store_current(data_dir: &Path, current: Value) {
    let _ = change(data_dir, |d| d["current"] = current);
}

fn session() -> &'static Mutex<Option<Value>> {
    static S: Mutex<Option<Value>> = Mutex::new(None);
    &S
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// The distraction patterns the launcher watches for.
pub fn patterns(list: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in list
        .split([',', ';', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .take(40)
    {
        if w.eq_ignore_ascii_case("x") {
            out.push(" / X".to_owned());
            out.push("x.com".to_owned());
        } else if w.eq_ignore_ascii_case("twitter") {
            out.push("Twitter".to_owned());
            out.push("twitter.com".to_owned());
        } else if w.chars().count() >= 2 {
            out.push(w.to_owned());
        }
    }
    out
}

/// The patterns of the user's own list.
pub fn watched(data_dir: &Path) -> Vec<String> {
    let d = load(data_dir);
    let list = d.get("distractions").and_then(Value::as_str);
    patterns(list.unwrap_or(DEFAULT_DISTRACTIONS))
}

/// Shows the state on every open page.
fn push() {
    crate::turns::broadcast_value(&json!({ "action": "focus", "state": public_state() }));
}

/// Ends the session when its time is up, or just after its last step.
fn arm(data_dir: &Path, after_last_step: bool) {
    // no runtime: a plain test
    let Ok(rt) = tokio::runtime::Handle::try_current() else {
        return;
    };
    let state = public_state();
    let wait = if after_last_step {
        1500
    } else {
        (state["endsAt"].as_i64().unwrap_or(0) - now_ms()).max(0)
    };
    let dir = data_dir.to_owned();
    rt.spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(wait as u64)).await;
        let now = public_state();
        // stopped, replaced, or a step unticked meanwhile
        if now["id"] == state["id"] && (!after_last_step || now["current"] == json!(-1)) {
            finish_with_ai(&dir, if after_last_step { "fini" } else { "temps" }).await;
        }
    });
}

async fn ask(data_dir: &Path, prompt: &str) -> Option<String> {
    let language = crate::settings::read_settings(data_dir)
        .get("language")
        .and_then(Value::as_str)
        .unwrap_or("fr")
        .to_owned();
    let prompt = if language == "fr" {
        prompt.to_owned()
    } else {
        format!(
            "{prompt}\n\nIMPORTANT : écris tous les textes (étapes, bilan) en {}, et non en français.",
            crate::languages::language_name(&language)
        )
    };
    // a session never waits longer for the AI: simple texts replace it
    let ask = crate::dialogue::complete(data_dir, "dialogue", "", &prompt, 1024, 15_000);
    tokio::time::timeout(std::time::Duration::from_secs(15), ask)
        .await
        .ok()
        .flatten()
}

/// Starts a session with the steps the AI writes.
pub async fn start_with_ai(
    data_dir: &Path,
    task: &str,
    minutes: f64,
    distractions: Option<&str>,
    agent_id: &str,
) -> Value {
    let valid = !task.trim().is_empty() && (5.0..=240.0).contains(&minutes.round());
    let listed = user_steps(task).is_some();
    let steps = if valid && !listed && public_state()["active"] != json!(true) {
        let task: String = task.trim().chars().take(TASK_MAX).collect();
        ask(data_dir, &format!("Découpe cette tâche de travail en 3 à 5 petites étapes concrètes, faisables en {minutes} minutes au total.
Tâche : « {task} »
Si l'utilisateur donne déjà ses étapes ou ses sous-tâches dans la tâche, reprends exactement les siennes, dans son ordre et avec ses mots, sans en ajouter ni en retirer, même s'il y en a plus de 5.
Sinon, règles : étapes courtes (moins de 70 caractères), verbe d'action au début, en français, tutoiement implicite, dans l'ordre où les faire. La dernière étape peut être de relire ou conclure.
Réponds UNIQUEMENT par un tableau JSON de chaînes, sans aucun autre texte. Exemple : [\"Ouvrir le document et relire le plan\", \"Rédiger l'introduction\"]")).await
    } else {
        None
    };
    start(
        data_dir,
        task,
        minutes,
        distractions,
        agent_id,
        steps.as_deref(),
    )
}

/// Ends the session at once, then adds the summary the AI writes.
pub async fn finish_with_ai(data_dir: &Path, reason: &str) -> Value {
    let s = match close(data_dir, reason) {
        Ok(s) => s,
        Err(e) => return e,
    };
    let list = |done: bool| {
        let steps = s["steps"].as_array().cloned().unwrap_or_default();
        let names: Vec<String> = steps
            .iter()
            .filter(|x| (x["done"] == json!(true)) == done)
            .filter_map(|x| x["text"].as_str().map(str::to_owned))
            .collect();
        if names.is_empty() {
            "aucune".to_owned()
        } else {
            names.join(" ; ")
        }
    };
    let why = match reason {
        "fini" => "toutes les étapes cochées",
        "temps" => "temps écoulé",
        _ => "arrêtée avant la fin",
    };
    let prompt = format!("Fais un petit bilan bienveillant d'une session de travail en mode focus, en français, en tutoyant.
Tâche : « {} »
Durée prévue : {} min ; durée réelle : {} min ({why}).
Étapes faites : {}
Étapes non faites : {}
Décrochages (site ou appli qui distrait ouvert) : {}
Écris 3 à 5 phrases courtes : ce qui est accompli, les décrochages sans juger, et un conseil concret pour la prochaine fois (par exemple par où reprendre). Texte simple, pas de titre, pas de liste, pas d'emoji.",
        s["task"].as_str().unwrap_or(""),
        s["minutes"],
        real_minutes(&s),
        list(true),
        list(false),
        s["distractions"].as_array().map_or(0, Vec::len),
    );
    let summary = ask(data_dir, &prompt).await;
    conclude(data_dir, s, reason, summary)
}

/// The state the page shows.
pub fn public_state() -> Value {
    let guard = session().lock().unwrap();
    let Some(s) = guard.as_ref() else {
        return json!({ "active": false });
    };
    let steps = s
        .get("steps")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let current = steps
        .iter()
        .position(|x| x.get("done").and_then(Value::as_bool) != Some(true));
    let distractions = s
        .get("distractions")
        .and_then(Value::as_array)
        .map(|a| a.len())
        .unwrap_or(0);
    json!({
        "active": s.get("active").and_then(Value::as_bool).unwrap_or(false),
        "id": s.get("id").cloned().unwrap_or(Value::Null),
        "task": s.get("task").cloned().unwrap_or(Value::Null),
        "minutes": s.get("minutes").cloned().unwrap_or(Value::Null),
        "agentId": s.get("agentId").and_then(Value::as_str).unwrap_or(""),
        "startedAt": s.get("startedAt").cloned().unwrap_or(Value::Null),
        "endsAt": s.get("endsAt").cloned().unwrap_or(Value::Null),
        "endedAt": s.get("endedAt").cloned().unwrap_or(Value::Null),
        "steps": steps,
        "current": current.map(|i| i as i64).unwrap_or(-1),
        "distractions": distractions,
        "summary": s.get("summary").and_then(Value::as_str).unwrap_or(""),
        "summaryPending": s.get("summaryPending").and_then(Value::as_bool).unwrap_or(false),
        "reason": s.get("reason").and_then(Value::as_str).unwrap_or(""),
    })
}

/// The steps the user already wrote in the task: a list, or "la tâche : étape 1, étape 2". They are kept
/// as they are, without asking the AI. Returns the name of the task and its steps.
fn user_steps(task: &str) -> Option<(String, Vec<String>)> {
    let bullet = Regex::new(r"^\s*(?:[-*•–]\s+(?:\[[ xX]?\]\s*)?|\d+\s*[.)]\s+)(.+)$").unwrap();
    let marks = Regex::new(r"^#+\s*|\*\*|\s*:\s*$").unwrap();
    let clean = |s: &str| marks.replace_all(s.trim(), "").trim().to_owned();
    let found = |title: String, steps: Vec<String>| {
        let steps: Vec<String> = steps
            .into_iter()
            .map(|s| s.trim().trim_end_matches(['.', ';', ',']).trim().to_owned())
            .filter(|s| !s.is_empty())
            .take(STEPS_MAX)
            .collect();
        (steps.len() >= 2).then_some((title, steps))
    };
    let lines: Vec<&str> = task.lines().filter(|l| !l.trim().is_empty()).collect();
    let listed: Vec<String> = lines
        .iter()
        .filter_map(|l| bullet.captures(l).map(|c| clean(&c[1])))
        .collect();
    if listed.len() >= 2 {
        let title = lines
            .iter()
            .find(|l| !bullet.is_match(l))
            .map(|l| clean(l))
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| listed.join(", "));
        return found(title, listed);
    }
    let first = *lines.first()?;
    if lines.len() >= 3 && first.trim_end().ends_with(':') {
        return found(clean(first), lines[1..].iter().map(|l| clean(l)).collect());
    }
    // one sentence: the colon is neither the one of an address nor of a time (10:30)
    let one = lines.join(" ");
    let colon = Regex::new(r":(?:\s|[^\s/\d])").unwrap().find(&one)?.start();
    let (title, rest) = one.split_at(colon);
    let parts: Vec<String> = Regex::new(r"\s*(?:[,;]|\s(?:puis|ensuite)\s)\s*")
        .unwrap()
        .split(&rest[1..])
        .map(clean)
        .filter(|s| !s.is_empty() && !s.starts_with("etc"))
        .collect();
    if title.trim().is_empty() || parts.iter().any(|s| s.chars().count() > 120) {
        return None;
    }
    found(clean(title), parts)
}

fn parse_steps(text: &str) -> Vec<String> {
    if let Some(m) = Regex::new(r"(?s)\[[\s\S]*\]").unwrap().find(text) {
        if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(m.as_str()) {
            let steps: Vec<String> = arr
                .iter()
                .map(|x| match x {
                    Value::String(s) => s.trim().to_owned(),
                    other => other
                        .get("text")
                        .or_else(|| other.get("step"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .to_owned(),
                })
                .filter(|s| !s.is_empty())
                .collect();
            if !steps.is_empty() {
                return steps.into_iter().take(STEPS_MAX).collect();
            }
        }
    }
    let bullet = Regex::new(r"^\s*(?:[-*•]|\d+[.)])\s*").unwrap();
    text.split('\n')
        .map(|l| bullet.replace(l, "").trim().to_owned())
        .filter(|l| !l.is_empty() && l.chars().count() < 160)
        .take(5)
        .collect()
}
/// Starts a session; the steps are the ones the AI wrote, or a simple fallback.
pub fn start(
    data_dir: &Path,
    task: &str,
    minutes: f64,
    distractions: Option<&str>,
    agent_id: &str,
    ai_text: Option<&str>,
) -> Value {
    let listed = user_steps(task);
    let task = listed
        .as_ref()
        .map_or(task, |(title, _)| title.as_str())
        .trim()
        .chars()
        .take(TASK_MAX)
        .collect::<String>();
    let agent_id = if Regex::new(r"^[0-9a-z-]{3,30}$").unwrap().is_match(agent_id) {
        agent_id.to_owned()
    } else {
        String::new()
    };
    let minutes = minutes.round() as i64;
    if task.is_empty() {
        return json!({ "error": "Dis-moi sur quoi tu veux travailler." });
    }
    if !(5..=240).contains(&minutes) {
        return json!({ "error": "Choisis une durée entre 5 minutes et 4 heures." });
    }
    if session()
        .lock()
        .unwrap()
        .as_ref()
        .map(|s| s.get("active").and_then(Value::as_bool).unwrap_or(false))
        .unwrap_or(false)
    {
        return json!({ "error": "Une session de focus est déjà en cours." });
    }
    if let Some(list) = distractions {
        let list: String = list.chars().take(1000).collect();
        let _ = change(data_dir, |d| d["distractions"] = json!(list));
    }
    let mut steps: Vec<String> = match listed {
        Some((_, own)) => own,
        None => ai_text.map(parse_steps).unwrap_or_default(),
    };
    if steps.len() < 2 {
        steps = vec![
            "Préparer ce qu'il te faut".to_owned(),
            if task.chars().count() < 70 {
                task.clone()
            } else {
                "Avancer sur la tâche".to_owned()
            },
            "Relire et conclure".to_owned(),
        ];
    }
    let now = now_ms();
    let id = chrono::DateTime::<chrono::Utc>::from_timestamp_millis(now)
        .unwrap_or_else(|| chrono::DateTime::<chrono::Utc>::from_timestamp(0, 0).unwrap())
        .format("%Y-%m-%dT%H-%M-%S-%3fZ")
        .to_string();
    let value = json!({
        "id": id,
        "active": true,
        "task": task,
        "minutes": minutes,
        "agentId": agent_id,
        "startedAt": now,
        "endsAt": now + minutes * 60000,
        "steps": steps.iter().map(|t| json!({ "text": t, "done": false, "at": Value::Null })).collect::<Vec<_>>(),
        "distractions": [],
    });
    *session().lock().unwrap() = Some(value.clone());
    store_current(data_dir, value);
    arm(data_dir, false);
    push();
    json!({ "ok": true, "state": public_state() })
}

/// Checks or unchecks one step.
pub fn set_step(data_dir: &Path, index: i64, done: bool) -> Value {
    let mut guard = session().lock().unwrap();
    let Some(s) = guard.as_mut() else {
        return json!({ "error": "Aucune session en cours." });
    };
    if s.get("active").and_then(Value::as_bool) != Some(true) {
        return json!({ "error": "Aucune session en cours." });
    }
    let Some(steps) = s.get_mut("steps").and_then(Value::as_array_mut) else {
        return json!({ "error": "Étape inconnue." });
    };
    let Some(st) = steps.get_mut(index.max(0) as usize) else {
        return json!({ "error": "Étape inconnue." });
    };
    st["done"] = json!(done);
    st["at"] = if done { json!(now_ms()) } else { Value::Null };
    let snapshot = s.clone();
    // before the session is let go: an older copy must not be written last
    store_current(data_dir, snapshot);
    drop(guard);
    push();
    let state = public_state();
    if state["current"] == json!(-1) {
        arm(data_dir, true);
    }
    json!({ "ok": true, "state": state })
}

/// Records a distraction (the site or app opened while working).
pub fn distracted(data_dir: &Path, title: &str) -> Value {
    let mut guard = session().lock().unwrap();
    let Some(s) = guard.as_mut() else {
        return json!({ "ok": false });
    };
    if s.get("active").and_then(Value::as_bool) != Some(true) {
        return json!({ "ok": false });
    }
    if let Some(list) = s.get_mut("distractions").and_then(Value::as_array_mut) {
        list.push(json!({ "at": now_ms(), "title": title.chars().take(120).collect::<String>() }));
    }
    let snapshot = s.clone();
    store_current(data_dir, snapshot);
    drop(guard);
    push();
    json!({ "ok": true })
}

/// The matched site name, never the full window title.
fn site_of(data_dir: &Path, title: &str) -> String {
    let list = load(data_dir)
        .get("distractions")
        .and_then(Value::as_str)
        .unwrap_or(DEFAULT_DISTRACTIONS)
        .to_owned();
    let lower = title.to_lowercase();
    let x_re = Regex::new(r" / X\b|x\.com").unwrap();
    for w in list
        .split([',', ';', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let hit = if w.eq_ignore_ascii_case("x") {
            x_re.is_match(title)
        } else {
            lower.contains(&w.to_lowercase())
        };
        if hit {
            return w.to_owned();
        }
    }
    "autre".to_owned()
}

/// Ends the session; the summary is the one the AI wrote, or a plain sentence.
pub fn finish(data_dir: &Path, reason: &str, ai_summary: Option<String>) -> Value {
    match close(data_dir, reason) {
        Ok(s) => conclude(data_dir, s, reason, ai_summary),
        Err(e) => e,
    }
}

fn real_minutes(s: &Value) -> i64 {
    let at = |k: &str| s.get(k).and_then(Value::as_i64).unwrap_or(0);
    let ms = at("endedAt") - at("startedAt");
    std::cmp::max(1, (ms as f64 / 60000.0).round() as i64)
}

/// The clock stops; the summary is still to come.
fn close(data_dir: &Path, reason: &str) -> Result<Value, Value> {
    let mut guard = session().lock().unwrap();
    let running = |s: &&mut Value| s.get("active").and_then(Value::as_bool) == Some(true);
    let Some(s) = guard.as_mut().filter(running) else {
        return Err(json!({ "error": "Aucune session en cours." }));
    };
    s["active"] = json!(false);
    s["endedAt"] = json!(now_ms());
    s["reason"] = json!(reason);
    s["summaryPending"] = json!(true);
    let snapshot = s.clone();
    store_current(data_dir, Value::Null);
    drop(guard);
    push();
    Ok(snapshot)
}

fn conclude(data_dir: &Path, snapshot: Value, reason: &str, ai_summary: Option<String>) -> Value {
    let steps = snapshot
        .get("steps")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let done = steps
        .iter()
        .filter(|x| x.get("done").and_then(Value::as_bool) == Some(true))
        .count();
    let distractions = snapshot
        .get("distractions")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let real_min = real_minutes(&snapshot);
    let summary = ai_summary
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            format!(
                "Tu as fait {done} étape{} sur {} en {real_min} minutes, avec {} décrochage{}.",
                if done > 1 { "s" } else { "" },
                steps.len(),
                distractions.len(),
                if distractions.len() > 1 { "s" } else { "" }
            )
        });
    let mut sites = serde_json::Map::new();
    for d in &distractions {
        let k = site_of(
            data_dir,
            d.get("title").and_then(Value::as_str).unwrap_or(""),
        );
        let n = sites.get(&k).and_then(Value::as_u64).unwrap_or(0) + 1;
        sites.insert(k, json!(n));
    }
    let entry = json!({
        "id": snapshot.get("id").cloned().unwrap_or(Value::Null),
        "task": snapshot.get("task").cloned().unwrap_or(Value::Null),
        "minutes": snapshot.get("minutes").cloned().unwrap_or(Value::Null),
        "agentId": snapshot.get("agentId").and_then(Value::as_str).unwrap_or(""),
        "realMinutes": real_min,
        "startedAt": snapshot.get("startedAt").cloned().unwrap_or(Value::Null),
        "endedAt": snapshot.get("endedAt").cloned().unwrap_or(Value::Null),
        "reason": reason,
        "steps": steps,
        "distractions": distractions.len(),
        "sites": Value::Object(sites),
        "summary": summary,
    });
    let _ = change(data_dir, |d| {
        let mut history: Vec<Value> = vec![entry];
        history.extend(d["history"].as_array().cloned().unwrap_or_default());
        history.truncate(200);
        d["history"] = json!(history);
    });
    {
        let mut g = session().lock().unwrap();
        // a new session may have started while the AI was writing
        if let Some(s) = g.as_mut().filter(|s| s["id"] == snapshot["id"]) {
            s["summary"] = json!(summary);
            s["summaryPending"] = json!(false);
        }
    }
    push();
    json!({ "ok": true, "state": public_state() })
}

/// The state, the settings and the last sessions.
pub fn info(data_dir: &Path) -> Value {
    let d = load(data_dir);
    json!({
        "state": public_state(),
        "distractions": d.get("distractions").and_then(Value::as_str).unwrap_or(DEFAULT_DISTRACTIONS),
        "defaultMinutes": d.get("defaultMinutes").and_then(Value::as_i64).unwrap_or(45),
        "durations": d.get("durations").cloned().unwrap_or_else(|| json!([25, 45, 60, 90])),
        "history": d.get("history").and_then(Value::as_array).map(|a| a.iter().take(30).cloned().collect::<Vec<_>>()).unwrap_or_default(),
    })
}

/// Saves the settings.
pub fn save_settings(
    data_dir: &Path,
    default_minutes: f64,
    distractions: &str,
    durations: &Value,
) -> Value {
    let m = default_minutes.round() as i64;
    if !(5..=240).contains(&m) {
        return json!({ "error": "Choisis une durée entre 5 et 240 minutes." });
    }
    let mut list: Vec<i64> = durations
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(Value::as_f64)
        .map(|x| x.round() as i64)
        .filter(|x| (5..=240).contains(x))
        .collect();
    list.sort_unstable();
    list.dedup();
    list.truncate(8);
    if list.is_empty() {
        return json!({ "error": "Garde au moins une durée." });
    }
    let d = if distractions.is_empty() {
        DEFAULT_DISTRACTIONS.to_owned()
    } else {
        distractions.chars().take(1000).collect()
    };
    let saved = change(data_dir, |file| {
        file["defaultMinutes"] = json!(m);
        file["durations"] = json!(list);
        file["distractions"] = json!(d);
    });
    match saved {
        Ok(()) => json!({ "ok": true }),
        Err(e) => json!({ "error": e }),
    }
}

/// Removes one past session.
pub fn remove_entry(data_dir: &Path, id: &str) -> Value {
    let removed = change(data_dir, |d| {
        if let Some(history) = d["history"].as_array_mut() {
            history.retain(|h| h.get("id").and_then(Value::as_str) != Some(id));
        }
    });
    match removed {
        Ok(()) => json!({ "ok": true }),
        Err(e) => json!({ "error": e }),
    }
}

/// Restores the session saved in focus.json when it is still running.
pub fn restore(data_dir: &Path) {
    let d = load(data_dir);
    if let Some(current) = d.get("current") {
        if current.get("active").and_then(Value::as_bool) == Some(true) {
            let ends = current.get("endsAt").and_then(Value::as_i64).unwrap_or(0);
            if ends > now_ms() {
                *session().lock().unwrap() = Some(current.clone());
                arm(data_dir, false);
            } else {
                *session().lock().unwrap() = Some(current.clone());
                let _ = finish(data_dir, "temps", None);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::safe_file::testing::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("nemos-focus-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn runs_a_session_with_fallback_steps() {
        let d = dir("run");
        *session().lock().unwrap() = None;
        assert!(start(&d, "", 25.0, None, "", None).get("error").is_some());
        assert!(start(&d, "Écrire le rapport", 3.0, None, "", None)
            .get("error")
            .is_some());
        let r = start(&d, "Écrire le rapport", 25.0, None, "nemos", None);
        assert_eq!(r["ok"], true);
        assert_eq!(r["state"]["active"], true);
        assert_eq!(r["state"]["steps"].as_array().unwrap().len(), 3);
        assert!(start(&d, "Autre", 25.0, None, "", None)
            .get("error")
            .is_some());
        assert_eq!(set_step(&d, 0, true)["ok"], true);
        assert_eq!(public_state()["current"], 1);
        assert_eq!(distracted(&d, "YouTube - x")["ok"], true);
        let r = finish(&d, "stop", None);
        assert_eq!(r["ok"], true);
        assert!(r["state"]["summary"].as_str().unwrap().contains("étape"));
        assert_eq!(info(&d)["history"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn saves_settings_and_removes_an_entry() {
        let d = dir("settings");
        assert!(save_settings(&d, 2.0, "", &json!([25]))
            .get("error")
            .is_some());
        assert!(save_settings(&d, 45.0, "", &json!([2]))
            .get("error")
            .is_some());
        save_settings(&d, 45.0, "YouTube", &json!([25, 45, 45, 60])).get("ok");
        let i = info(&d);
        assert_eq!(i["defaultMinutes"], 45);
        assert_eq!(i["durations"], json!([25, 45, 60]));
        assert_eq!(i["distractions"], "YouTube");
        assert_eq!(remove_entry(&d, "x")["ok"], true);
    }

    #[test]
    fn keeps_the_steps_the_user_wrote() {
        let own = |t: &str| user_steps(t).map(|(title, s)| (title, s.join("|")));
        let some = |a: &str, b: &str| Some((a.to_owned(), b.to_owned()));
        assert_eq!(
            own("Rapport : relire le plan, écrire l'intro, envoyer à Paul"),
            some("Rapport", "relire le plan|écrire l'intro|envoyer à Paul")
        );
        assert_eq!(
            own("**Site**\n- la page d'accueil\n- le menu : version mobile\n1. publier"),
            some("Site", "la page d'accueil|le menu : version mobile|publier")
        );
        assert_eq!(
            own("Compta :\ntrier les factures\nles payer"),
            some("Compta", "trier les factures|les payer")
        );
        assert_eq!(own("Écrire le rapport, vite"), None);
        assert_eq!(own("Appeler Paul à 10:30, puis Marie"), None);
        assert_eq!(own("Relire https://exemple.fr/a, puis répondre"), None);
        assert_eq!(own("Rapport : le finir"), None);
    }

    #[test]
    fn expands_the_distraction_patterns() {
        let p = patterns("X, Twitter, YouTube");
        assert!(p.contains(&" / X".to_owned()));
        assert!(p.contains(&"x.com".to_owned()));
        assert!(p.contains(&"twitter.com".to_owned()));
        assert!(p.contains(&"YouTube".to_owned()));
    }

    #[test]
    fn a_damaged_file_is_kept_beside_the_new_one() {
        let d = tempfile::tempdir().unwrap();
        let cut = r#"{ "history": [{ "id": "2026-"#;
        std::fs::write(file(d.path()), cut).unwrap();
        save_settings(d.path(), 45.0, "YouTube", &json!([25]));
        assert_eq!(info(d.path())["distractions"], "YouTube");
        assert_eq!(asides(d.path(), "focus"), [cut]);
    }

    #[cfg(unix)]
    #[test]
    fn a_file_that_cannot_be_read_is_not_replaced() {
        let d = tempfile::tempdir().unwrap();
        let old = r#"{"history":[{"id":"un"}]}"#;
        let left = unreadable(&file(d.path()), old, || {
            save_settings(d.path(), 45.0, "YouTube", &json!([25]));
            remove_entry(d.path(), "deux");
        });
        assert_eq!(left, old);
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_write_is_told() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(file(d.path()), r#"{"history":[{"id":"un"}]}"#).unwrap();
        locked(d.path(), || {
            let told = json!({ "error": NOT_SAVED });
            assert_eq!(save_settings(d.path(), 45.0, "", &json!([25])), told);
            assert_eq!(remove_entry(d.path(), "un"), told);
        });
        assert_eq!(info(d.path())["history"].as_array().unwrap().len(), 1);
    }
}
