// The tasks of a meeting sent to a to-do app other than Notion: Todoist through its REST API and a personal token,
// Things (macOS) through its URL scheme, without an account.

use serde_json::{json, Value};

use crate::js::string;

pub const TODOIST_API: &str = "https://api.todoist.com";

const UNREACHABLE: &str = "Impossible de joindre Todoist (vérifie ta connexion).";
const REFUSED: &str =
    "Todoist refuse ce jeton : colle-le à nouveau dans Réglages > Connecteurs > Todoist.";

pub(crate) struct Task {
    pub(crate) title: String,
    pub(crate) due: String,
    pub(crate) notes: String,
}

/// A meeting's checked tasks, whatever the app: a title, a due day it cannot misread, a note saying where it comes from.
pub(crate) fn checked(tasks: &Value, meeting: &str) -> Vec<Task> {
    let from = if meeting.is_empty() {
        String::new()
    } else {
        format!("Issue de la réunion « {meeting} »")
    };
    tasks
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| !string(t.get("title")).trim().is_empty())
        .take(30)
        .map(|t| {
            let due = string(t.get("due"));
            let said = string(t.get("description")).trim().to_owned();
            Task {
                title: string(t.get("title")).trim().chars().take(500).collect(),
                due: if crate::notion::whole_day(&due) {
                    due
                } else {
                    String::new()
                },
                notes: [said, from.clone()]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n\n"),
            }
        })
        .collect()
}

/// The id of a Todoist project, from the id itself or the project's link (…/project/name-<id>).
pub fn todoist_project(raw: &str) -> Result<String, String> {
    let raw = raw.trim();
    let last = raw
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("")
        .split(['?', '#'])
        .next()
        .unwrap_or("");
    let id = if raw.contains('/') {
        last.rsplit('-').next().unwrap_or("")
    } else {
        last
    };
    if id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric()) {
        Ok(id.to_owned())
    } else {
        Err("Colle l'identifiant du projet Todoist, ou son lien.".to_owned())
    }
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|_| UNREACHABLE.to_owned())
}

fn refusal(status: u16) -> String {
    if status == 401 || status == 403 {
        REFUSED.to_owned()
    } else if status == 429 {
        "Todoist reçoit trop de demandes : réessaie dans une minute.".to_owned()
    } else {
        format!("Todoist refuse la tâche ({status}).")
    }
}

/// Creates each task in Todoist, one request each; `{ ok, created, failed }`, or the first refusal when none went in.
pub async fn todoist_create(
    base: &str,
    token: &str,
    project: &str,
    tasks: &Value,
    meeting: &str,
) -> Result<Value, String> {
    let list = checked(tasks, meeting);
    if list.is_empty() {
        return Err("Aucune tâche à créer.".to_owned());
    }
    if token.is_empty() {
        return Err("Colle d'abord ton jeton Todoist dans Réglages > Connecteurs.".to_owned());
    }
    let http = client()?;
    let url = format!("{}/api/v1/tasks", base.trim_end_matches('/'));
    let (mut created, mut first_error) = (0, None);
    for t in &list {
        let mut body = json!({ "content": t.title, "description": t.notes });
        if !t.due.is_empty() {
            body["due_date"] = json!(t.due);
        }
        if !project.is_empty() {
            body["project_id"] = json!(project);
        }
        let error = match http.post(&url).bearer_auth(token).json(&body).send().await {
            Ok(r) if r.status().is_success() => {
                created += 1;
                continue;
            }
            Ok(r) => refusal(r.status().as_u16()),
            Err(_) => UNREACHABLE.to_owned(),
        };
        // a refused token or no network: the next ones would fail the same way
        let stop = error == REFUSED || error == UNREACHABLE;
        first_error.get_or_insert(error);
        if stop {
            break;
        }
    }
    match first_error {
        Some(e) if created == 0 => Err(e),
        _ => Ok(json!({ "ok": true, "created": created, "failed": list.len() - created })),
    }
}

/// "Tester": one read of the projects with the token.
pub async fn todoist_check(base: &str, token: &str) -> Result<String, String> {
    if token.is_empty() {
        return Err("Colle d'abord ton jeton Todoist.".to_owned());
    }
    let url = format!("{}/api/v1/projects?limit=1", base.trim_end_matches('/'));
    match client()?.get(url).bearer_auth(token).send().await {
        Ok(r) if r.status().is_success() => Ok("Todoist accepte ton jeton.".to_owned()),
        Ok(r) => Err(refusal(r.status().as_u16())),
        Err(_) => Err(UNREACHABLE.to_owned()),
    }
}

/// Every byte but the unreserved ones escaped, so the link stays one plain argument.
fn escape(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// The `things:///json` link that adds the tasks to the Things inbox; empty when there is none.
pub fn things_url(tasks: &Value, meeting: &str) -> String {
    let todos: Vec<Value> = checked(tasks, meeting)
        .into_iter()
        .map(|t| {
            let mut a = json!({ "title": t.title });
            if !t.notes.is_empty() {
                a["notes"] = json!(t.notes);
            }
            if !t.due.is_empty() {
                a["deadline"] = json!(t.due);
            }
            json!({ "type": "to-do", "attributes": a })
        })
        .collect();
    if todos.is_empty() {
        return String::new();
    }
    format!(
        "things:///json?reveal=true&data={}",
        escape(&Value::Array(todos).to_string())
    )
}

/// Opens a Things link with `open`; it fails when no app handles `things:`.
pub async fn things_open(url: &str) -> Result<(), String> {
    if std::env::consts::OS != "macos" {
        return Err("Things n'existe que sur Mac.".to_owned());
    }
    let (cmd, args) = crate::open_url::command(url, "macos");
    let run = tokio::process::Command::new(cmd)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    match tokio::time::timeout(std::time::Duration::from_secs(15), run).await {
        Ok(Ok(s)) if s.success() => Ok(()),
        Ok(Ok(_)) => Err("Things n'est pas installé sur ce Mac.".to_owned()),
        _ => Err("Impossible d'ouvrir Things.".to_owned()),
    }
}

/// Sends the tasks to the app of a Todoist or Things connector (with its secret, as `connectors::full` gives it).
pub async fn create(c: &Value, tasks: &Value, meeting: &str) -> Result<Value, String> {
    if string(c.get("type")) == "things" {
        let url = things_url(tasks, meeting);
        if url.is_empty() {
            return Err("Aucune tâche à créer.".to_owned());
        }
        things_open(&url).await?;
        let n = checked(tasks, meeting).len();
        return Ok(json!({ "ok": true, "created": n, "failed": 0 }));
    }
    todoist_create(
        TODOIST_API,
        &string(c.get("token")),
        &string(c.get("project")),
        tasks,
        meeting,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// A one-route HTTP server on this computer: answers each request with `status` and `body`, and hands back
    /// what it received.
    async fn fake(
        status: u16,
        body: &'static str,
    ) -> (String, tokio::sync::mpsc::UnboundedReceiver<String>) {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = listener.accept().await {
                let mut got = Vec::new();
                let mut buf = [0u8; 8192];
                loop {
                    let n = s.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    got.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&got).to_string();
                    if let Some(end) = text.find("\r\n\r\n") {
                        let len = text[..end]
                            .lines()
                            .find_map(|l| {
                                l.to_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                            })
                            .unwrap_or(0);
                        if got.len() >= end + 4 + len {
                            break;
                        }
                    }
                }
                let _ = tx.send(String::from_utf8_lossy(&got).to_string());
                let answer = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = s.write_all(answer.as_bytes()).await;
                let _ = s.shutdown().await;
            }
        });
        (base, rx)
    }

    #[tokio::test]
    async fn creates_the_tasks_in_todoist() {
        let (base, mut seen) = fake(200, r#"{"id":"6X7rM8997g3RQmvh","content":"x"}"#).await;
        let tasks = json!([
            { "title": "Appeler Léa", "due": "2026-12-24", "description": "Pour le devis" },
            { "title": "  " },
            { "title": "Relire le contrat", "due": "demain" }
        ]);
        let r = todoist_create(
            &base,
            "0123456789abcdef",
            "6XGgm6PHrGgMpCFX",
            &tasks,
            "Point client",
        )
        .await
        .unwrap();
        assert_eq!(r, json!({ "ok": true, "created": 2, "failed": 0 }));
        let first = seen.recv().await.unwrap();
        assert!(first.starts_with("POST /api/v1/tasks "), "{first}");
        assert!(first
            .to_lowercase()
            .contains("authorization: bearer 0123456789abcdef"));
        let body: Value =
            serde_json::from_str(&first[first.find("\r\n\r\n").unwrap() + 4..]).unwrap();
        assert_eq!(body["content"], "Appeler Léa");
        assert_eq!(body["due_date"], "2026-12-24");
        assert_eq!(body["project_id"], "6XGgm6PHrGgMpCFX");
        assert_eq!(
            body["description"],
            "Pour le devis\n\nIssue de la réunion « Point client »"
        );
        let second = seen.recv().await.unwrap();
        let body: Value =
            serde_json::from_str(&second[second.find("\r\n\r\n").unwrap() + 4..]).unwrap();
        // a due day Todoist could misread is left out
        assert!(body.get("due_date").is_none(), "{body}");
        // no project: the inbox
        todoist_create(&base, "t", "", &json!([{ "title": "Relire" }]), "")
            .await
            .unwrap();
        let third = seen.recv().await.unwrap();
        assert!(!third.contains("project_id"), "{third}");
    }

    #[tokio::test]
    async fn says_in_french_why_todoist_refused() {
        let (base, _seen) = fake(401, r#"{"error":"Unauthorized"}"#).await;
        let tasks = json!([{ "title": "Appeler Léa" }]);
        let e = todoist_create(&base, "bad", "", &tasks, "")
            .await
            .unwrap_err();
        assert!(e.contains("jeton"), "{e}");
        assert!(todoist_check(&base, "bad")
            .await
            .unwrap_err()
            .contains("jeton"));
        let (base, _seen) = fake(200, r#"{"results":[]}"#).await;
        assert!(todoist_check(&base, "good").await.is_ok());
        assert!(todoist_create(&base, "t", "", &json!([]), "")
            .await
            .is_err());
        // nobody listens there
        let e = todoist_create("http://127.0.0.1:9", "t", "", &tasks, "")
            .await
            .unwrap_err();
        assert!(e.contains("Impossible de joindre Todoist"), "{e}");
    }

    #[test]
    fn reads_a_todoist_project_from_its_link() {
        assert_eq!(todoist_project("").unwrap(), "");
        assert_eq!(
            todoist_project(" 6XGgm6PHrGgMpCFX ").unwrap(),
            "6XGgm6PHrGgMpCFX"
        );
        assert_eq!(
            todoist_project("https://app.todoist.com/app/project/travail-6XGgm6PHrGgMpCFX")
                .unwrap(),
            "6XGgm6PHrGgMpCFX"
        );
        assert!(todoist_project("pas un projet !").is_err());
    }

    #[test]
    fn builds_the_things_link() {
        let tasks = json!([
            { "title": "Appeler Léa & Paul", "due": "2026-12-24", "description": "Pour le devis" },
            { "title": "Relire" }
        ]);
        let url = things_url(&tasks, "Point");
        assert!(url.starts_with("things:///json?reveal=true&data="), "{url}");
        // nothing but unreserved characters and escapes: no space, quote or & reaches `open`
        let data = url.split("data=").nth(1).unwrap();
        assert!(
            data.chars()
                .all(|c| c.is_ascii_alphanumeric() || "-._~%".contains(c)),
            "{data}"
        );
        let decoded = url::form_urlencoded::parse(format!("data={data}").as_bytes())
            .next()
            .unwrap()
            .1
            .to_string();
        let v: Value = serde_json::from_str(&decoded).unwrap();
        assert_eq!(
            v,
            json!([
                { "type": "to-do", "attributes": { "title": "Appeler Léa & Paul", "deadline": "2026-12-24",
                    "notes": "Pour le devis\n\nIssue de la réunion « Point »" } },
                { "type": "to-do", "attributes": { "title": "Relire", "notes": "Issue de la réunion « Point »" } }
            ])
        );
        assert_eq!(string(Some(&json!(things_url(&json!([]), "")))), "");
    }
}
