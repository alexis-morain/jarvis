// Meeting summary templates (#408): the built-in plans and the ones the user saved, kept in
// modeles-synthese.json. Port of the template part of summary.js (the AI writing of a summary
// itself needs the chat turn, #603, and is not here).

use std::path::{Path, PathBuf};

use regex::Regex;
use serde_json::{json, Map, Value};

fn re(pattern: &str) -> &'static Regex {
    crate::regex_once::optional_regex(pattern).unwrap()
}

use crate::js::{string, truncate_chars};

/// id, name, plan of the built-in templates, in the order the page shows them.
pub const TEMPLATES: [(&str, &str, &str); 4] = [
    (
        "reunion",
        "Réunion",
        "## Résumé\n(deux à quatre phrases : l'objet de la réunion et ce qu'il faut en retenir)\n## Points clés\n## Décisions\n## Actions\n(une puce par action : **qui** — quoi — échéance si elle a été dite)\n## Questions en suspens",
    ),
    (
        "client",
        "Point client / projet",
        "## Résumé\n## Contexte et enjeux du client\n## Ce qui a été présenté ou proposé\n## Retours du client\n## Décisions\n## Prochaines étapes\n(une puce par action : **qui** — quoi — échéance si elle a été dite)\n## Points de vigilance",
    ),
    (
        "coaching",
        "Séance de coaching",
        "## Thème de la séance\n## Ce que la personne a exploré\n## Prises de conscience\n## Engagements d'ici la prochaine séance\n(une puce par engagement, formulé avec les mots de la personne quand c'est possible)\n## Ressources évoquées\n## Pistes pour la prochaine séance",
    ),
    (
        "decouverte",
        "Entretien découverte",
        "## La personne ou la structure\n## Situation actuelle\n## Besoins et difficultés\n## Opportunités\n## Suite convenue",
    ),
];

fn file(data_dir: &Path) -> PathBuf {
    data_dir.join("modeles-synthese.json")
}

fn read_user(data_dir: &Path) -> Vec<Value> {
    std::fs::read_to_string(file(data_dir))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|d| d.get("templates").and_then(Value::as_array).cloned())
        .unwrap_or_default()
}

fn write_user(data_dir: &Path, list: &[Value]) {
    let _ = std::fs::create_dir_all(data_dir);
    if let Ok(text) = serde_json::to_string_pretty(&json!({ "templates": list })) {
        let _ = std::fs::write(file(data_dir), text);
    }
}

fn all_templates(data_dir: &Path) -> Vec<(String, Value)> {
    let user = read_user(data_dir);
    let mut out: Vec<(String, Value)> = Vec::new();
    for (id, name, plan) in TEMPLATES {
        let u = user
            .iter()
            .find(|x| x.get("id").and_then(Value::as_str) == Some(id));
        let n = string(u.and_then(|x| x.get("name")));
        let p = string(u.and_then(|x| x.get("plan")));
        out.push((
            id.to_owned(),
            json!({
                "name": if n.is_empty() { name.to_owned() } else { n },
                "plan": if p.is_empty() { plan.to_owned() } else { p },
                "builtin": true,
                "modified": u.is_some(),
            }),
        ));
    }
    for u in &user {
        let id = string(u.get("id"));
        let name = string(u.get("name"));
        let plan = string(u.get("plan"));
        if !TEMPLATES.iter().any(|(i, ..)| *i == id) && !name.is_empty() && !plan.is_empty() {
            out.push((
                id,
                json!({ "name": name, "plan": plan, "builtin": false, "modified": false }),
            ));
        }
    }
    out
}

/// The templates the page shows: the built-ins then the saved ones.
pub fn templates(data_dir: &Path) -> Value {
    Value::Array(
        all_templates(data_dir)
            .into_iter()
            .map(|(id, t)| {
                let mut m = t.as_object().cloned().unwrap_or_default();
                m.insert("id".to_owned(), json!(id));
                Value::Object(m)
            })
            .collect(),
    )
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn to_base36(mut n: i64) -> String {
    const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if n <= 0 {
        return "0".to_owned();
    }
    let mut out: Vec<u8> = Vec::new();
    while n > 0 {
        out.push(DIGITS[(n % 36) as usize]);
        n /= 36;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_else(|_| "0".to_owned())
}

/// Saves a template (a new one, or the built-in of the same id) and returns the whole list.
pub fn save_template(data_dir: &Path, b: &Value) -> Value {
    let name = truncate_chars(string(b.get("name")).trim(), 80);
    let plan = truncate_chars(string(b.get("plan")).trim(), 6000);
    if name.is_empty() || plan.is_empty() {
        return json!({ "error": "Donne un nom et un plan au modèle." });
    }
    let raw = string(b.get("id"));
    let id = if Regex::new(r"^[a-z0-9-]{2,40}$").unwrap().is_match(&raw) {
        raw
    } else {
        format!("perso-{}", to_base36(now_ms()))
    };
    let mut list: Vec<Value> = read_user(data_dir)
        .into_iter()
        .filter(|x| string(x.get("id")) != id)
        .collect();
    list.push(json!({ "id": id, "name": name, "plan": plan }));
    write_user(data_dir, &list);
    json!({ "ok": true, "id": id, "templates": templates(data_dir) })
}

/// Forgets one saved template.
pub fn remove_template(data_dir: &Path, id: &str) -> Value {
    let list: Vec<Value> = read_user(data_dir)
        .into_iter()
        .filter(|x| string(x.get("id")) != id)
        .collect();
    write_user(data_dir, &list);
    json!({ "ok": true, "templates": templates(data_dir) })
}

/// Rough token estimate (ollama.js `tokens`): about 3 characters a token in our languages, one in
/// the scripts without spaces or with few merges.
pub fn tokens(text: &str) -> f64 {
    let wide = text
        .chars()
        .filter(|c| ('\u{0400}'..='\u{1fff}').contains(c) || ('\u{2e80}'..='\u{ffff}').contains(c))
        .count();
    let len = text.chars().count();
    (((len - wide) as f64) / 3.0 + wide as f64 / 1.3).ceil()
}

const MONTHS_LONG: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

const WEEKDAYS: [&str; 7] = [
    "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche",
];

pub(crate) fn paris_time(iso: &str, fmt: &str) -> String {
    match chrono::DateTime::parse_from_rfc3339(iso) {
        Ok(d) => d
            .with_timezone(&chrono_tz::Europe::Paris)
            .format(fmt)
            .to_string(),
        Err(_) => String::new(),
    }
}

/// "lundi 12 décembre 2026 à 14:30" (fr-FR, full date, short time, Paris).
pub fn fr_full_datetime(iso: &str) -> String {
    let Ok(d) = chrono::DateTime::parse_from_rfc3339(iso) else {
        return iso.to_owned();
    };
    let d = d.with_timezone(&chrono_tz::Europe::Paris);
    let weekday = WEEKDAYS
        .get((chrono::Datelike::weekday(&d).num_days_from_monday() as usize).min(6))
        .copied()
        .unwrap_or("");
    let month = MONTHS_LONG
        .get((chrono::Datelike::month(&d) as usize).saturating_sub(1))
        .copied()
        .unwrap_or("");
    format!(
        "{weekday} {} {month} {} à {}",
        chrono::Datelike::day(&d),
        chrono::Datelike::year(&d),
        d.format("%H:%M")
    )
}

/// The transcript as "[14:30] Moi : …" lines.
pub fn transcript_text(m: &Value) -> String {
    m.get("transcript")
        .and_then(Value::as_array)
        .map(|t| {
            t.iter()
                .map(|s| {
                    format!(
                        "[{}] {} : {}",
                        paris_time(&string(s.get("at")), "%H:%M"),
                        string(s.get("speaker")),
                        string(s.get("text"))
                    )
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

/// The template a meeting's title suggests.
pub fn guess_template(m: &Value) -> String {
    let t = string(m.get("title")).to_lowercase();
    if re(r"coach|séance|seance").is_match(&t) {
        return "coaching".to_owned();
    }
    if re(r"découverte|decouverte|premier (rdv|rendez|échange|echange)").is_match(&t) {
        return "decouverte".to_owned();
    }
    if re(r"client|projet|devis|offre|proposition|kick").is_match(&t) {
        return "client".to_owned();
    }
    "reunion".to_owned()
}

const TRANSCRIPT_MAX: usize = 200000;
const NOTES_MAX: usize = 40000;

/// The prompt of the summary; `in_place` is what a model with little room is given instead (#515).
pub fn build_prompt(
    m: &Value,
    plan: &str,
    in_place: Option<(String, String)>,
    lang: &str,
) -> String {
    let notes: String = match &in_place {
        Some((n, _)) => n.clone(),
        None => string(m.get("notes"))
            .chars()
            .take(NOTES_MAX)
            .collect::<String>(),
    };
    let transcript: String = match &in_place {
        Some((_, t)) => t.clone(),
        None => {
            let full = transcript_text(m);
            let len = full.chars().count();
            full.chars()
                .skip(len.saturating_sub(TRANSCRIPT_MAX))
                .collect()
        }
    };
    let who: Vec<String> = m
        .get("attendees")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|x| {
                    let n = string(x.get("name"));
                    if n.is_empty() {
                        string(x.get("email"))
                    } else {
                        n
                    }
                })
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let when = {
        let e = string(m.get("eventStart"));
        if !e.is_empty() {
            e
        } else {
            let s = string(m.get("startedAt"));
            if !s.is_empty() {
                s
            } else {
                string(m.get("createdAt"))
            }
        }
    };
    let language = if lang.is_empty() { "fr" } else { lang };
    format!(
        "Tu rédiges le compte rendu d'un rendez-vous, {}, pour l'utilisateur (« Moi » dans la transcription).

Titre : {}
Date : {}
Participants : Moi{}

RÈGLES
- Les notes de l'utilisateur sont l'ossature : ce qu'il a noté est important, garde-le et complète-le avec la transcription.
- REPÈRE : chaque ligne qui reprend une note de l'utilisateur (même reformulée ou complétée) commence par le symbole ◆ juste après le tiret (« - ◆ texte ») ou en début de ligne. Les lignes qui viennent seulement de la transcription n'ont pas ce symbole. Ne mets jamais ◆ dans les titres.
- N'invente rien. Si une section n'a pas de contenu, écris « — » sous son titre.
- Reste concis et concret : des phrases courtes, des puces, les chiffres, noms et dates exacts.
- Format : markdown simple uniquement (## titres, - puces, **gras**). Pas de tableau, pas d'emoji, pas de titre principal.
- Les interlocuteurs non identifiés s'appellent « Interlocuteur 1 », « Interlocuteur 2 » : garde ces noms, ou utilise un prénom s'il est clair dans la transcription.

PLAN À SUIVRE
{plan}

NOTES DE L'UTILISATEUR
\"\"\"
{}
\"\"\"

TRANSCRIPTION{}
\"\"\"
{}
\"\"\"",
        if language != "fr" {
            format!(
                "EN {} : traduis aussi les titres de section du plan",
                crate::languages::language_name(language).to_uppercase()
            )
        } else {
            "en français".to_owned()
        },
        {
            let t = string(m.get("title"));
            if t.is_empty() { "Sans titre".to_owned() } else { t }
        },
        fr_full_datetime(&when),
        if who.is_empty() {
            String::new()
        } else {
            format!(", {}", who.join(", "))
        },
        if notes.trim().is_empty() {
            "(aucune note)".to_owned()
        } else {
            notes
        },
        if in_place.is_some() {
            " (notes prises au fil de la réunion, dans l'ordre : sers-toi de toutes, du début à la fin)"
        } else {
            ""
        },
        if transcript.trim().is_empty() {
            "(aucune transcription)".to_owned()
        } else {
            transcript
        }
    )
}

fn strip_code_fence(text: &str) -> String {
    let t = re(r"(?i)^```(?:markdown)?\s*")
        .replace(text, "")
        .to_string();
    let t = re(r"```\s*$").replace(&t, "").to_string();
    t.trim().to_owned()
}

/// Who answers and writes for a meeting: the agent just chosen, kept in the note, else the note's, else Nemos.
pub fn meeting_agent(data_dir: &Path, id: &str, chosen: &str) -> String {
    let _editing = crate::meetings::editing();
    let m = crate::meetings::read(data_dir, id);
    let kept = m
        .as_ref()
        .map(|m| string(m.get("agentId")))
        .unwrap_or_default();
    if chosen.is_empty() {
        return kept;
    }
    let known = crate::agents::for_known(data_dir, chosen);
    if let (Some(mut m), true) = (m, known && kept != chosen) {
        m["agentId"] = json!(chosen);
        crate::meetings::write(data_dir, &m);
    }
    chosen.to_owned()
}

/// Writes the summary of a meeting with the RÉUNION app's list; keeps it in the note (#408).
/// `agent_id`: who writes it, the meeting's own agent when empty.
pub async fn generate(data_dir: &Path, id: &str, template_id: &str, agent_id: &str) -> Value {
    let Some(m) = crate::meetings::read(data_dir, id).map(|m| crate::speakers::named(&m)) else {
        return json!({ "error": "Note introuvable." });
    };
    let transcript = transcript_text(&m);
    let notes = string(m.get("notes"));
    if transcript.is_empty() && notes.trim().is_empty() {
        return json!({ "error": "Rien à synthétiser : la note et la transcription sont vides." });
    }
    let all: Map<String, Value> = all_templates(data_dir).into_iter().collect();
    let saved = string(m.get("summaryTemplate"));
    let tpl_id = if all.contains_key(template_id) {
        template_id.to_owned()
    } else if all.contains_key(&saved) {
        saved
    } else {
        guess_template(&m)
    };
    let plan = all
        .get(&tpl_id)
        .map(|t| string(t.get("plan")))
        .unwrap_or_default();
    let settings = crate::settings::read_settings(data_dir);
    let lang = string(settings.get("language"));
    let prompt = build_prompt(&m, &plan, None, &lang);
    let system = format!(
        "Tu rédiges des comptes rendus de réunion fidèles et concis, en {}.",
        crate::languages::language_name(if lang.is_empty() { "fr" } else { &lang })
    );
    // an agent removed, paused or at its daily cap since: Nemos writes the summary rather than none
    let who = meeting_agent(data_dir, id, agent_id);
    let mut agent = crate::agents::for_app(data_dir, &who, "reunion", "app", false);
    if agent.get("error").is_some() {
        agent = crate::agents::for_app(data_dir, crate::agents::NEMOS, "reunion", "app", false);
    }
    let system = system
        + &crate::agents::identity_prompt(
            data_dir,
            &string(agent["agent"].get("id")),
            "never",
            "reunion",
        );
    let list = agent["chain"].as_array().cloned().unwrap_or_default();
    let Some(raw) =
        crate::dialogue::complete_with(data_dir, &list, &system, &prompt, 12000, 300_000).await
    else {
        return json!({ "error": "Réponse vide de l'IA." });
    };
    let text = strip_code_fence(&raw);
    if text.is_empty() {
        return json!({ "error": "Réponse vide de l'IA." });
    }
    let _editing = crate::meetings::editing();
    // deleted meanwhile: it does not come back
    let Some(mut fresh) = crate::meetings::read(data_dir, id) else {
        return json!({ "error": "Note introuvable." });
    };
    fresh["summary"] = json!(text);
    fresh["summaryTemplate"] = json!(tpl_id);
    fresh["summaryAt"] = json!(crate::meetings::now_iso());
    fresh["summaryCut"] =
        json!(transcript.chars().count() > TRANSCRIPT_MAX || notes.chars().count() > NOTES_MAX);
    crate::meetings::write(data_dir, &fresh);
    json!({
        "summary": text,
        "summaryTemplate": tpl_id,
        "summaryAt": fresh["summaryAt"],
        "summaryCut": fresh["summaryCut"],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("nemos-tpl-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_agent_chosen_waits_for_the_other_edits() {
        let d = dir("agent-lock");
        let id = string(crate::meetings::create(&d, &json!({})).get("id"));
        let m = crate::meetings::tests::waits_its_turn(&d, &id, || {
            meeting_agent(&d, &id, crate::agents::NEMOS);
        });
        assert_eq!(m.unwrap()["agentId"], crate::agents::NEMOS);
    }

    #[test]
    fn shows_the_builtins_then_the_saved_ones() {
        let d = dir("list");
        let t = templates(&d);
        assert_eq!(t.as_array().unwrap().len(), 4);
        assert_eq!(t[0]["id"], "reunion");
        assert_eq!(t[0]["builtin"], true);
        assert_eq!(t[0]["modified"], false);
        assert!(t[0]["plan"].as_str().unwrap().contains("Points clés"));
    }

    #[test]
    fn saves_edits_and_removes_a_template() {
        let d = dir("crud");
        assert!(save_template(&d, &json!({ "name": "Sans plan" }))
            .get("error")
            .is_some());
        let r = save_template(
            &d,
            &json!({ "id": "client", "name": "Client à moi", "plan": "## Mon plan" }),
        );
        assert_eq!(r["ok"], true);
        let list = templates(&d);
        assert_eq!(list.as_array().unwrap().len(), 4);
        let client = list
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == "client")
            .unwrap();
        assert_eq!(client["name"], "Client à moi");
        assert_eq!(client["modified"], true);
        let r = save_template(&d, &json!({ "name": "Perso", "plan": "## Plan" }));
        assert!(r["id"].as_str().unwrap().starts_with("perso-"));
        assert_eq!(templates(&d).as_array().unwrap().len(), 5);
        remove_template(&d, r["id"].as_str().unwrap());
        assert_eq!(templates(&d).as_array().unwrap().len(), 4);
    }
}
