// The studios (#751): what Nemos may do for the user, each turned on or off in Settings > Créateurs et plugins. All on by default.
// The documents ones are kept in reglages.json; the web search and the computer control in actions.json, where
// local_tools.rs already reads them.

use std::path::Path;

use serde_json::{json, Map, Value};

use crate::local_tools;
use crate::settings::{read_raw_settings, save_settings};

pub const WEB: &str = "web";
pub const PC: &str = "pc";
/// The piloted browser (#787): a family of the computer control, so it is off whenever that one is.
pub const BROWSER: &str = "navigateur";

/// id, name shown (public/studios-ui.js has the rest).
pub const ALL: [(&str, &str); 7] = [
    (WEB, "Recherche web"),
    (BROWSER, "Navigateur"),
    ("maquettes", "Maquettes"),
    ("documents", "Documents"),
    ("tableurs", "Tableurs"),
    ("presentations", "Présentations"),
    (PC, "Contrôle de l'ordinateur"),
];

/// The order the model writes when the user wants a studio that is off (tools.rs `extract`).
pub const TOOL: &str = "studio";

fn known(id: &str) -> Option<&'static (&'static str, &'static str)> {
    ALL.iter().find(|s| s.0 == id)
}

pub fn label(id: &str) -> &'static str {
    known(id).map_or("", |s| s.1)
}

/// The studio that makes this kind of file (office.rs `KINDS`).
pub fn of_kind(kind: &str) -> &'static str {
    match kind {
        "html" => "maquettes",
        "xlsx" => "tableurs",
        "pptx" => "presentations",
        _ => "documents",
    }
}

/// The documents studios of reglages.json: absent means on.
pub fn normalize(raw: Option<&Value>) -> Value {
    let out: Map<String, Value> = ALL
        .iter()
        .filter(|s| ![WEB, PC, BROWSER].contains(&s.0))
        .map(|(id, _)| {
            let off = raw.and_then(|r| r.get(id)) == Some(&json!(false));
            ((*id).to_owned(), json!(!off))
        })
        .collect();
    Value::Object(out)
}

pub fn is_on(data_dir: &Path, id: &str) -> bool {
    match id {
        WEB => local_tools::read(data_dir)["families"]["web"] == json!(true),
        PC => local_tools::read(data_dir)["enabled"] == json!(true),
        BROWSER => {
            let s = local_tools::read(data_dir);
            s["enabled"] == json!(true) && s["families"]["browser"] == json!(true)
        }
        _ => normalize(read_raw_settings(data_dir).get("studios"))[id] == json!(true),
    }
}

pub fn set(data_dir: &Path, id: &str, on: bool) -> Result<(), String> {
    match id {
        WEB => local_tools::save(data_dir, &json!({ "families": { "web": on } })),
        PC => local_tools::save(data_dir, &json!({ "enabled": on })),
        // never turns the whole computer control on by itself
        BROWSER if on && !is_on(data_dir, PC) => {
            return Err("Active d'abord « Contrôle de l'ordinateur ».".to_owned());
        }
        BROWSER => local_tools::save(data_dir, &json!({ "families": { "browser": on } })),
        _ if known(id).is_some() => {
            let mut all = normalize(read_raw_settings(data_dir).get("studios"));
            all[id] = json!(on);
            save_settings(data_dir, &json!({ "studios": all }))
        }
        _ => return Err("Réglage inconnu.".to_owned()),
    };
    if is_on(data_dir, id) == on {
        Ok(())
    } else {
        Err("Impossible d'enregistrer.".to_owned())
    }
}

/// For the page: `{ web: true, … }`.
pub fn state(data_dir: &Path) -> Value {
    let all: Map<String, Value> = ALL
        .iter()
        .map(|(id, _)| ((*id).to_owned(), json!(is_on(data_dir, id))))
        .collect();
    Value::Object(all)
}

/// Shown when a studio that is off is asked for.
pub fn off_message(id: &str) -> String {
    format!("« {} » est désactivé.", label(id))
}

/// Tells the model what is off, so that it offers to turn it on instead of doing without.
pub fn prompt_section(data_dir: &Path) -> String {
    let off: Vec<String> = ALL
        .iter()
        .filter(|(id, _)| !is_on(data_dir, id))
        .map(|(id, name)| format!("{name} ({id})"))
        .collect();
    if off.is_empty() {
        return String::new();
    }
    format!(
        "\n\nFONCTIONS DÉSACTIVÉES PAR L'UTILISATEUR : {}. N'en propose jamais l'usage de toi-même. S'il te demande clairement une chose qui en a besoin, dis en une phrase que cette fonction est désactivée et finis par la balise [[OUTIL: {TOOL} | {{\"id\": \"identifiant entre parenthèses\"}}]] : Nemos affiche un bouton pour l'activer. Ne fais rien d'autre à la place.",
        off.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_is_on_until_turned_off() {
        let _turn = crate::local_shell::TEST_TURN.blocking_lock();
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        assert!(ALL.iter().all(|(id, _)| is_on(d, id)));
        assert_eq!(prompt_section(d), "");
        for (id, name) in ALL {
            set(d, id, false).unwrap();
            assert_eq!(state(d)[id], json!(false), "{id}");
            // one at a time: the others stay as they are
            let on = ALL.iter().filter(|(x, _)| is_on(d, x)).count();
            // the browser goes with the computer control
            let off = if id == PC { 2 } else { 1 };
            assert_eq!(on, ALL.len() - off, "{id}");
            assert!(prompt_section(d).contains(&format!("{name} ({id})")));
            if id == PC {
                assert!(set(d, BROWSER, true).is_err());
            }
            set(d, id, true).unwrap();
        }
        assert!(set(d, "autre", false).is_err());
    }

    #[test]
    fn other_settings_do_not_turn_a_studio_on() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        set(d, "tableurs", false).unwrap();
        save_settings(d, &json!({ "length": "court" }));
        assert!(!is_on(d, "tableurs"));
        assert!(is_on(d, "documents"));
    }
}
