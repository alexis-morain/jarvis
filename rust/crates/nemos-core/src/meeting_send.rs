// What leaves a meeting: its report to Notion, by e-mail or to a chat, and its tasks. Port of the /api/meeting/<id>/export,
// /email, /tasks and /send routes of server.js. An error carries its HTTP status.

use std::path::Path;

use serde_json::{json, Map, Value};

use crate::notion::{attendees, end_of, enhanced, spoken, start_of, text, title_of, whole_day};
use crate::{
    activity, connectors, dialogue, languages, mcp_tasks, meetings, notion, settings, speakers,
};

type Sent = Result<Value, (u16, String)>;

fn bad(e: String) -> (u16, String) {
    (400, e)
}

fn sent_out(data_dir: &Path, c: &Value, failed: bool, to: &str) {
    let what = match text(c, "name") {
        n if n.is_empty() => text(c, "type"),
        n => n,
    };
    activity::add(
        data_dir,
        &activity::Entry {
            type_: "envoi",
            what: &what,
            target: to,
            auto: false,
            status: if failed { "error" } else { "ok" },
            agent: "",
        },
    );
}

/// The meeting with the names the user chose for its speakers.
fn read_named(data_dir: &Path, id: &str) -> Option<Value> {
    meetings::read(data_dir, id).map(|m| speakers::named(&m))
}

/// Runs one of them; `action`: "export", "email", "tasks", "tasks/extract", "tasks/destinations", "send".
pub async fn run(data_dir: &Path, id: &str, action: &str, b: &Value) -> Sent {
    let m = read_named(data_dir, id).ok_or((404, "Note introuvable.".to_owned()))?;
    let connector = |wanted: &[&str]| {
        connectors::full(data_dir, &text(b, "connector"))
            .filter(|c| wanted.contains(&text(c, "type").as_str()))
            .ok_or((404, "Connecteur introuvable.".to_owned()))
    };
    match action {
        "export" => export(data_dir, id, &connector(&["notion"])?, &m, b).await,
        "email" => {
            let c = connector(&["email"])?;
            let (subject, html) = (text(b, "subject"), text(b, "html"));
            let r = crate::mailer::send(
                &c,
                &text(&c, "password"),
                &b["to"],
                &b["cc"],
                &subject,
                &html,
            )
            .await;
            let failed = r.get("error").is_some();
            sent_out(data_dir, &c, failed, &text(b, "to"));
            crate::connector::ok(r).map_err(bad)
        }
        "send" => {
            let c = connector(&["slack", "discord", "teams", "gchat", "webhook"])?;
            let r = connectors::post(&c, &message(&m, &c["template"]), &event(&m)).await;
            sent_out(data_dir, &c, r.get("error").is_some(), "");
            crate::connector::ok(r).map_err(bad)
        }
        "tasks/extract" => extract(data_dir, &m).await,
        "tasks/destinations" => Ok(json!({ "mcp": mcp_tasks::destinations(data_dir, &m) })),
        "tasks" => tasks(data_dir, &m, b).await,
        _ => Err((404, "Introuvable.".to_owned())),
    }
}

async fn export(data_dir: &Path, id: &str, c: &Value, m: &Value, b: &Value) -> Sent {
    let r = notion::export_meeting(data_dir, c, m, b).await;
    sent_out(data_dir, c, r.is_err(), "");
    let r = r.map_err(bad)?;
    // read again: the meeting may have changed while Notion was writing
    let _editing = meetings::editing();
    let kept = meetings::read(data_dir, id);
    // deleted meanwhile: the page exists in Notion, the note does not come back
    let deleted = kept.is_none();
    let mut fresh = kept.unwrap_or_else(|| m.clone());
    // values picked for one connector mean nothing to another one's bases
    let mut values = if fresh["exported"]["connector"] == c["id"] {
        fresh["exported"]["values"]
            .as_object()
            .cloned()
            .unwrap_or_default()
    } else {
        Map::new()
    };
    for (k, v) in b["values"].as_object().into_iter().flatten() {
        if !crate::js::string(Some(v)).is_empty() {
            values.insert(k.clone(), v.clone());
        }
    }
    fresh["exported"] = json!({
        "url": r["url"], "at": meetings::now_iso(), "updated": r["updated"], "connector": c["id"], "values": values,
    });
    if !deleted {
        meetings::write(data_dir, &fresh);
    }
    Ok(
        json!({ "ok": true, "url": r["url"], "updated": r["updated"], "exported": fresh["exported"] }),
    )
}

async fn tasks(data_dir: &Path, m: &Value, b: &Value) -> Sent {
    let server = text(b, "mcp");
    if !server.is_empty() {
        let r = mcp_tasks::create(data_dir, &text(m, "id"), &title_of(m), b).await;
        let all = r.as_ref().is_ok_and(|r| {
            notion::items(r, "results")
                .all(|x| x["state"] == json!("created") || x["state"] == json!("already"))
        });
        sent_out(
            data_dir,
            &json!({ "name": mcp_tasks::name_of(data_dir, &server) }),
            !all,
            "",
        );
        if r.as_ref().is_ok_and(|r| r["ok"] == json!(true)) {
            keep_tasks(data_dir, &text(m, "id"), &b["tasks"]);
        }
        return r.map_err(bad);
    }
    let app = connectors::full(data_dir, &text(b, "connector"))
        .filter(|c| ["todoist", "things"].contains(&text(c, "type").as_str()));
    if let Some(c) = app {
        let r = crate::task_apps::create(&c, &b["tasks"], &title_of(m)).await;
        sent_out(data_dir, &c, r.is_err(), "");
        if r.is_ok() {
            keep_tasks(data_dir, &text(m, "id"), &b["tasks"]);
        }
        return r.map_err(bad);
    }
    // the connector chosen in the Send menu, else the one the meeting was filed with (the tasks then link to the same
    // pages), else the first with a task base
    let c = [text(b, "connector"), text(&m["exported"], "connector")]
        .iter()
        .filter_map(|id| connectors::full(data_dir, id))
        .find(|c| text(c, "type") == "notion" && !text(c, "tasksDb").is_empty())
        .or_else(|| {
            connectors::list(data_dir)
                .iter()
                .find(|c| {
                    c.get("type") == Some(&json!("notion")) && c.get("tasks") == Some(&json!(true))
                })
                .and_then(|c| connectors::full(data_dir, &crate::js::string(c.get("id"))))
        })
        .ok_or((
            400,
            "Choisis ta base de tâches dans les réglages de l'app Réunions.".to_owned(),
        ))?;
    let values = if m["exported"]["connector"] == c["id"] {
        m["exported"]["values"].clone()
    } else {
        Value::Null
    };
    let r = notion::create_tasks(data_dir, &c, &b["tasks"], &values, &title_of(m)).await;
    sent_out(data_dir, &c, r.is_err(), "");
    if r.is_ok() {
        keep_tasks(data_dir, &text(m, "id"), &b["tasks"]);
    }
    r.map_err(bad)
}

/// The meeting's tasks, last found or sent, kept in its note for the webhook.
fn keep_tasks(data_dir: &Path, id: &str, tasks: &Value) {
    let _editing = meetings::editing();
    let Some(mut fresh) = meetings::read(data_dir, id) else {
        return;
    };
    let list: Vec<Value> = tasks.as_array().into_iter().flatten()
        .filter(|t| !text(t, "title").trim().is_empty())
        .take(30)
        .map(|t| json!({ "title": text(t, "title"), "due": text(t, "due"), "description": text(t, "description") }))
        .collect();
    fresh["tasks"] = json!(list);
    meetings::write(data_dir, &fresh);
}

/// The tasks the AI finds in the report, for the user to check.
async fn extract(data_dir: &Path, m: &Value) -> Sent {
    let better = enhanced(m);
    let src = if better.is_empty() {
        text(m, "notes")
    } else {
        better
    };
    let transcript: String = if src.chars().count() > 200 {
        String::new()
    } else {
        crate::summary_templates::transcript_text(m)
            .chars()
            .take(30000)
            .collect()
    };
    if src.trim().is_empty() && transcript.trim().is_empty() {
        return Err(bad(
            "Cette réunion n'a pas encore de notes ni de transcription.".to_owned(),
        ));
    }
    let title = title_of(m);
    let today = chrono::Utc::now().format("%Y-%m-%d");
    let language = text(&settings::read_settings(data_dir), "language");
    let lang = if language.is_empty() || language == "fr" {
        String::new()
    } else {
        format!(
            " Écris les titres et descriptions en {}.",
            languages::language_name(&language)
        )
    };
    let heard = if transcript.is_empty() {
        String::new()
    } else {
        format!("\nTRANSCRIPTION :\n{transcript}")
    };
    let prompt = format!(
        "Voici le compte rendu d'une réunion « {title} » (aujourd'hui : {today}).
Liste les actions à faire PAR L'UTILISATEUR (ou à suivre par lui) qui en ressortent. Réponds UNIQUEMENT avec du JSON valide, sans texte autour :
{{\"tasks\":[{{\"title\":\"verbe à l'infinitif + objet, court\",\"due\":\"AAAA-MM-JJ ou vide\",\"description\":\"une phrase de contexte\"}}]}}
Pas plus de 12 tâches. Liste vide s'il n'y a aucune action.{lang}

{src}
{heard}"
    );
    // without a usable model the chain only says its answer is empty
    let (st, keys) = (
        settings::read_settings(data_dir),
        crate::keys::read_keys(data_dir),
    );
    let usable = crate::agents::chain_for(data_dir, None, "reunion", false)
        .iter()
        .any(|i| crate::ai_settings::item_usable(data_dir, "chat", i, &st, &keys));
    if !usable {
        return Err(bad(dialogue::NO_CHAT_MODEL.to_owned()));
    }
    let raw = dialogue::complete(data_dir, "reunion", "", &prompt, 4000, 120_000)
        .await
        .ok_or_else(|| bad("Réponse vide de l'IA.".to_owned()))?;
    let linked = m["exported"]["values"]
        .as_object()
        .is_some_and(|v| !v.is_empty());
    let found = parse_tasks(&raw);
    keep_tasks(data_dir, &text(m, "id"), &json!(found));
    Ok(json!({ "ok": true, "tasks": found, "linked": linked, "title": title }))
}

fn parse_tasks(raw: &str) -> Vec<Value> {
    let cut = |s: String, n: usize| s.chars().take(n).collect::<String>();
    let json_text = match (raw.find('{'), raw.rfind('}')) {
        (Some(a), Some(b)) if a < b => &raw[a..=b],
        _ => return Vec::new(),
    };
    let v: Value = serde_json::from_str(json_text).unwrap_or_default();
    notion::items(&v, "tasks")
        .filter(|t| !text(t, "title").trim().is_empty())
        .take(12)
        .map(|t| {
            let due = text(t, "due");
            json!({
                "title": cut(text(t, "title"), 200),
                "due": if whole_day(&due) { due } else { String::new() },
                "description": cut(text(t, "description"), 500),
            })
        })
        .collect()
}

/// The message of a chat, in the connector's own template when it has one.
fn message(m: &Value, template: &Value) -> String {
    let said = [
        enhanced(m),
        text(m, "notes"),
        "(pas encore de notes)".to_owned(),
    ]
    .into_iter()
    .find(|x| !x.is_empty())
    .unwrap_or_default();
    let start = start_of(m);
    // "lundi 21 décembre 2026 à 14:30"
    let when = if start.is_empty() {
        String::new()
    } else {
        crate::summary_templates::fr_full_datetime(&start)
    };
    let body = text(template, "body");
    if body.is_empty() {
        let head = if when.is_empty() {
            title_of(m)
        } else {
            format!("{} — {when}", title_of(m))
        };
        return format!("{head}\n\n{said}");
    }
    let day = when
        .split(" à ")
        .next()
        .and_then(|d| d.rsplit_once(' '))
        .map_or("", |d| d.0);
    let values = json!({
        "titre": title_of(m), "date": day, "participants": attendees(m).join(", "), "compte rendu": said,
    });
    connectors::fill_template(&body, values.as_object().unwrap())
}

/// The fields a webhook receives.
fn event(m: &Value) -> Value {
    let or_null = |s: String| {
        if s.is_empty() {
            Value::Null
        } else {
            json!(s)
        }
    };
    let transcript: Vec<String> = spoken(m)
        .into_iter()
        .map(|(who, said)| {
            let who = who.split(" (").next().unwrap_or("").to_owned();
            if who == "?" {
                said
            } else {
                format!("{who} : {said}")
            }
        })
        .collect();
    json!({ "event": "meeting", "meeting": {
        "title": title_of(m), "start": or_null(start_of(m)), "end": or_null(end_of(m)), "attendees": attendees(m),
        "enhancedNotes": enhanced(m), "notes": text(m, "notes"), "transcript": transcript.join("\n"),
        "tasks": notion::items(m, "tasks").cloned().collect::<Vec<_>>(),
    } })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_tasks_the_ai_lists() {
        let raw = "Voici :\n```json\n{\"tasks\":[{\"title\":\"Appeler Léa\",\"due\":\"demain\"},{\"title\":\" \"}]}\n```";
        assert_eq!(
            json!(parse_tasks(raw)),
            json!([{ "title": "Appeler Léa", "due": "", "description": "" }])
        );
        assert!(parse_tasks("rien").is_empty());
    }

    #[test]
    fn writes_the_message_of_a_meeting() {
        let m =
            json!({ "title": "Point", "startedAt": "2026-12-21T13:30:00Z", "summary": "◆ Décidé" });
        assert_eq!(
            message(&m, &Value::Null),
            "Point — lundi 21 décembre 2026 à 14:30\n\nDécidé"
        );
        let t = json!({ "body": "{titre}, {date}\nAvec {participants}\n{compte rendu}" });
        assert_eq!(message(&m, &t), "Point, lundi 21 décembre\nDécidé");
    }

    #[test]
    fn sends_the_names_chosen_for_the_speakers() {
        let dir = tempfile::tempdir().unwrap();
        let m = json!({
            "id": "2026-12-22-1000-wxyz", "title": "Point",
            "speakerNames": { "Les autres": "Claire" },
            "transcript": [
                { "speaker": "Moi", "text": "Bonjour", "at": "2026-12-22T09:00:00Z" },
                { "speaker": "Les autres", "text": "Salut", "at": "2026-12-22T09:00:05Z" }
            ]
        });
        meetings::write(dir.path(), &m);
        let hook = event(&read_named(dir.path(), "2026-12-22-1000-wxyz").unwrap());
        assert_eq!(
            hook["meeting"]["transcript"],
            "Moi : Bonjour\nClaire : Salut"
        );
    }

    #[test]
    fn the_tasks_wait_for_the_other_edits() {
        let dir = tempfile::tempdir().unwrap();
        let id = "2026-12-22-1000-wait";
        meetings::write(dir.path(), &json!({ "id": id, "title": "Point" }));
        let m = meetings::tests::waits_its_turn(dir.path(), id, || {
            keep_tasks(dir.path(), id, &json!([{ "title": "Appeler Léa" }]));
        });
        assert_eq!(
            event(&m.unwrap())["meeting"]["tasks"][0]["title"],
            "Appeler Léa"
        );
    }

    #[tokio::test]
    async fn gives_the_webhook_the_tasks_of_the_meeting() {
        let dir = tempfile::tempdir().unwrap();
        let id = "2026-12-22-1000-task";
        meetings::write(dir.path(), &json!({ "id": id, "title": "Point" }));
        let m = meetings::read(dir.path(), id).unwrap();
        assert_eq!(event(&m)["meeting"]["tasks"], json!([]));
        keep_tasks(
            dir.path(),
            id,
            &json!([{ "title": "Appeler Léa", "due": "2026-12-24", "description": "Devis", "extra": 1 }, { "title": "" }]),
        );
        let m = meetings::read(dir.path(), id).unwrap();
        assert_eq!(
            event(&m)["meeting"]["tasks"],
            json!([{ "title": "Appeler Léa", "due": "2026-12-24", "description": "Devis" }])
        );
    }

    #[tokio::test]
    async fn asks_for_an_ai_before_finding_the_tasks() {
        let dir = tempfile::tempdir().unwrap();
        let id = "2026-12-22-1000-noai";
        meetings::write(
            dir.path(),
            &json!({ "id": id, "title": "Point", "notes": "Léa envoie le devis vendredi." }),
        );
        let (status, e) = run(dir.path(), id, "tasks/extract", &json!({}))
            .await
            .unwrap_err();
        assert_eq!(status, 400);
        assert_eq!(e, dialogue::NO_CHAT_MODEL);
    }

    #[tokio::test]
    async fn sends_the_tasks_to_the_app_chosen() {
        let dir = tempfile::tempdir().unwrap();
        let id = "2026-12-22-1000-todo";
        meetings::write(dir.path(), &json!({ "id": id, "title": "Point" }));
        let c = connectors::create(dir.path(), &json!({ "type": "todoist", "name": "Todoist" }))
            .unwrap();
        let b = json!({ "connector": c["connector"]["id"], "tasks": [{ "title": "Appeler Léa" }] });
        // no token yet: Todoist is asked for, not Notion
        let (status, e) = run(dir.path(), id, "tasks", &b).await.unwrap_err();
        assert_eq!(status, 400);
        assert!(e.contains("jeton Todoist"), "{e}");
    }
}
