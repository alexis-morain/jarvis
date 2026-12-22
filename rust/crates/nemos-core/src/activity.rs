// Activity (#507): what Nemos and the agents did on this computer and outside, for the "Activité"
// window of the home page. One JSON line per action in activite.log: when, who, what, on what, how it
// was allowed, how it ended. Never the content nor a key. Entries older than 90 days go, here and in
// the two older journals (actions.log, agents.log). Port of activity.js.

use std::path::Path;
use std::sync::atomic::{AtomicI64, Ordering};

use regex::Regex;
use serde_json::{json, Value};

use crate::keys::read_keys;

pub const KEEP_DAYS: i64 = 90;
const MAX_LINES: usize = 20000;
const DAY: i64 = 86_400_000;
pub const TYPES: [&str; 7] = [
    "ordinateur",
    "fichiers",
    "commande",
    "web",
    "mcp",
    "envoi",
    "agent",
];

static PURGED_AT: AtomicI64 = AtomicI64::new(0);

tokio::task_local! {
    /// The agent answering now: whatever its turn starts, however deep, is noted under its name.
    static ACTING: String;
}

/// Runs a turn under the name of the agent that answers.
pub async fn acting<F: std::future::Future>(name: &str, f: F) -> F::Output {
    ACTING.scope(name.to_owned(), f).await
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn iso_of_ms(ms: i64) -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms)
        .unwrap_or_else(|| chrono::DateTime::<chrono::Utc>::from_timestamp(0, 0).unwrap())
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// A key-shaped run of characters is replaced, so a secret never reaches the journal.
fn keylike() -> &'static [Regex] {
    static RE: std::sync::OnceLock<Vec<Regex>> = std::sync::OnceLock::new();
    RE.get_or_init(|| vec![
        Regex::new(r"(?i)\b(sk|pk|rk|xox[abprs]|gh[pousr]|glpat|ntn|secret|AIza|gsk|hf|xkeysib)[-_][\w-]{8,}").unwrap(),
        Regex::new(r"\bAIza[\w-]{20,}").unwrap(),
        Regex::new(r"(?i)\b(Bearer|Basic)\s+[\w.~+/=-]{8,}").unwrap(),
        Regex::new(r#"(?i)((?:api[-_]?key|token|password|passwd|pwd|secret|mot ?de ?passe)["']?\s*[=:]\s*)("[^"]*"|'[^']*'|\S+)"#).unwrap(),
        Regex::new(r"(://[^/\s:@]+:)[^@\s]+@").unwrap(),
    ])
}

/// Collapses whitespace, masks the known secrets and key-shaped runs, then cuts to `n`.
pub fn clean(secrets: &[String], s: &str, n: usize) -> String {
    let collapsed = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut t = collapsed;
    for k in secrets {
        if k.len() >= 8 {
            t = t.replace(k.as_str(), "•••");
        }
    }
    let re = keylike();
    t = re[3].replace_all(&t, "${1}•••").into_owned();
    t = re[4].replace_all(&t, "${1}•••@").into_owned();
    t = re[0].replace_all(&t, "•••").into_owned();
    t = re[1].replace_all(&t, "•••").into_owned();
    t = re[2].replace_all(&t, "${1} •••").into_owned();
    t.chars().take(n).collect()
}

fn secrets_of(data_dir: &Path) -> Vec<String> {
    read_keys(data_dir).into_values().collect()
}

/// What one action looks like before it is written.
pub struct Entry<'a> {
    pub type_: &'a str,
    pub what: &'a str,
    pub target: &'a str,
    pub auto: bool,
    pub status: &'a str,
    pub agent: &'a str,
}

/// Appends one line, purging the old entries once a day like the Node module.
pub fn add(data_dir: &Path, e: &Entry) {
    let now = now_ms();
    if now - PURGED_AT.load(Ordering::Relaxed) > DAY {
        purge(data_dir, now);
    }
    let secrets = secrets_of(data_dir);
    let agent = if e.agent.is_empty() {
        ACTING
            .try_with(|a| a.clone())
            .unwrap_or_else(|_| "Nemos".to_owned())
    } else {
        e.agent.to_owned()
    };
    let type_ = if TYPES.contains(&e.type_) {
        e.type_
    } else {
        "ordinateur"
    };
    let line = json!({
        "at": iso_of_ms(now),
        "agent": clean(&secrets, &agent, 60),
        "type": type_,
        "what": clean(&secrets, e.what, 80),
        "target": clean(&secrets, e.target, 200),
        "auto": e.auto,
        "status": if e.status.is_empty() { "ok" } else { e.status },
    });
    let _ = std::fs::create_dir_all(data_dir);
    let path = data_dir.join("activite.log");
    let mut body = std::fs::read_to_string(&path).unwrap_or_default();
    body.push_str(&line.to_string());
    body.push('\n');
    let _ = std::fs::write(&path, body);
}

/// A line of actions.log (local-tools.js). `by`: clic, voix (+ " (contenu web)"), utilisateur,
/// lecture, mode x, toujours, plan = nobody was asked.
pub fn local(data_dir: &Path, tool: &str, name: &str, target: &str, result: &str, by: &str) {
    if by == "plan" && result.starts_with("ok") {
        return; // a step of something already noted as a whole
    }
    let type_ = if tool == "pc-commande" {
        "commande"
    } else if tool.starts_with("pc-fichiers") {
        "fichiers"
    } else if Regex::new(r"^pc-(recherche|lire-page|navigateur|telecharger)")
        .unwrap()
        .is_match(tool)
    {
        "web"
    } else {
        "ordinateur"
    };
    let asked = Regex::new(r"^(clic|voix|utilisateur|page|raccourci)")
        .unwrap()
        .is_match(by);
    let status = if result.starts_with("ok") {
        "ok"
    } else if result.starts_with("refus") {
        "refused"
    } else if Regex::new(r"^(annul|expir|rien en cours|actions annul)")
        .unwrap()
        .is_match(result)
    {
        "cancelled"
    } else {
        "error"
    };
    add(
        data_dir,
        &Entry {
            type_,
            what: name,
            target,
            auto: !asked,
            status,
            agent: "",
        },
    );
}

/// The kept entries, newest first.
pub fn read(data_dir: &Path, max: usize) -> Vec<Value> {
    let text = std::fs::read_to_string(data_dir.join("activite.log")).unwrap_or_default();
    let from = now_ms() - KEEP_DAYS * DAY;
    let mut out: Vec<Value> = Vec::new();
    for line in text.lines().rev() {
        if out.len() >= max {
            break;
        }
        if line.is_empty() {
            continue;
        }
        if let Ok(e) = serde_json::from_str::<Value>(line) {
            let at = e
                .get("at")
                .and_then(Value::as_str)
                .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                .map(|d| d.timestamp_millis())
                .unwrap_or(0);
            if at >= from {
                out.push(e);
            }
        }
    }
    out
}

/// Drops the entries older than 90 days from the three journals.
pub fn purge(data_dir: &Path, now: i64) {
    PURGED_AT.store(now, Ordering::Relaxed);
    let limit = iso_of_ms(now - KEEP_DAYS * DAY);
    let re = Regex::new(r#"^(?:\{"at":")?(\d{4}-\d\d-\d\dT[\d:.]+Z)"#).unwrap();
    for name in [
        "activite.log",
        "actions.log",
        "actions.log.1",
        "agents.log",
        "agents.old.log",
    ] {
        let file = data_dir.join(name);
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let lines: Vec<&str> = text.lines().filter(|l| !l.is_empty()).collect();
        let mut kept: Vec<&str> = lines
            .iter()
            .copied()
            .filter(|l| match re.captures(l) {
                Some(c) => c.get(1).map(|m| m.as_str()).unwrap_or("") >= limit.as_str(),
                None => true,
            })
            .collect();
        if kept.len() > MAX_LINES {
            kept = kept.split_off(kept.len() - MAX_LINES);
        }
        if kept.len() == lines.len() {
            continue;
        }
        let body = if kept.is_empty() {
            String::new()
        } else {
            kept.join("\n") + "\n"
        };
        let _ = std::fs::write(&file, body);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("nemos-activity-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn masks_keys_and_cuts() {
        let secrets = vec!["abcdefghijklmnop".to_owned()];
        let out = clean(
            &secrets,
            "il a dit abcdefghijklmnop et sk-abcdefghijklmn",
            200,
        );
        assert!(!out.contains("abcdefghijklmnop"), "{out}");
        assert!(out.contains("•••"), "{out}");
    }

    #[test]
    fn writes_and_reads_lines() {
        let d = dir("write");
        add(
            &d,
            &Entry {
                type_: "mcp",
                what: "Ouvrir",
                target: "https://x.test/?q=secret",
                auto: true,
                status: "ok",
                agent: "Nemos",
            },
        );
        local(&d, "pc-commande", "Lister", "/tmp", "ok", "clic");
        local(&d, "pc-commande", "Lister", "/tmp", "ok", "plan");
        let lines = read(&d, 10);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["type"], "commande");
        assert_eq!(lines[0]["status"], "ok");
        assert_eq!(lines[1]["type"], "mcp");
    }

    #[test]
    fn local_maps_types_and_statuses() {
        let d = dir("local");
        local(&d, "pc-fichiers", "Lister", "x", "ok", "clic");
        local(&d, "pc-recherche", "Chercher", "x", "refusé : non", "clic");
        local(&d, "pc-ouvrir", "Ouvrir", "x", "annulé", "utilisateur");
        local(&d, "pc-commande", "Lancer", "x", "échec", "mode smart");
        let lines = read(&d, 10);
        let by_status: Vec<&str> = lines
            .iter()
            .map(|l| l["status"].as_str().unwrap())
            .collect();
        assert!(by_status.contains(&"ok"));
        assert!(by_status.contains(&"refused"));
        assert!(by_status.contains(&"cancelled"));
        assert!(by_status.contains(&"error"));
        assert_eq!(lines[3]["type"], "fichiers");
        assert_eq!(lines[3]["auto"], false);
        assert_eq!(lines[0]["auto"], true);
    }
}
