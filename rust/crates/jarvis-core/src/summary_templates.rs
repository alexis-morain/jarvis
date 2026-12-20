// Meeting summary templates (#408): the built-in plans and the ones the user saved, kept in
// modeles-synthese.json. Port of the template part of summary.js (the AI writing of a summary
// itself needs the chat turn, #603, and is not here).

use std::path::{Path, PathBuf};

use regex::Regex;
use serde_json::{json, Value};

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

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("jarvis-tpl-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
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
