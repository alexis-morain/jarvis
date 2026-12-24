// Keyboard shortcuts of Nemos, kept in raccourcis.json: the desktop host rereads the file when it
// changes. A shortcut is a string of keys joined by "+": "Ctrl+Win". A tap shortcut ending with its
// last key repeated ("Ctrl+Win+Win") means: hold the other keys and press that key twice.
// Port of shortcuts.js.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use regex::Regex;
use serde_json::{json, Map, Value};

pub const FILE: &str = "raccourcis.json";
pub const MODS: [&str; 4] = ["Ctrl", "Alt", "Shift", "Win"];

/// Windows alone lets a program see Ctrl or Windows pressed on their own: elsewhere a shortcut ends with a real key.
const NEEDS_KEY: bool = !cfg!(windows);

// The Assistant's Alt + Windows is gone (#625): an older raccourcis.json that still has it is read without it.
pub const FIELDS: [(&str, &str, &str); 5] = [
    // field, default, name
    (
        "talk",
        if NEEDS_KEY {
            "Ctrl+Shift+Space"
        } else {
            "Ctrl+Win"
        },
        "Dictée",
    ),
    (
        "handsfree",
        if NEEDS_KEY {
            "Ctrl+Shift+Space+Space"
        } else {
            "Ctrl+Win+Win"
        },
        "Dictée en mode mains libres",
    ),
    ("dialog", "Ctrl+Space", "Parler à Nemos"),
    (
        "dialogfree",
        "Ctrl+Space+Space",
        "Parler à Nemos en mode mains libres",
    ),
    // the text selected in another app, asked about in the Assistant (#739)
    (
        SELECTION,
        if NEEDS_KEY {
            "Ctrl+Win+E"
        } else {
            // Ctrl + Windows held on the way would start the dictation
            "Shift+Win+E"
        },
        "Demander sur le texte sélectionné",
    ),
];
const SELECTION: &str = "selection";

static AVAILABLE: AtomicBool = AtomicBool::new(false);

/// The desktop host sees the keys, and the windows of the other apps: not under Wayland.
pub fn set_available(on: bool) {
    AVAILABLE.store(on, Ordering::Relaxed);
}

pub fn available() -> bool {
    AVAILABLE.load(Ordering::Relaxed)
}

fn name_of(field: &str) -> &'static str {
    FIELDS
        .iter()
        .find(|(f, ..)| *f == field)
        .map(|(_, _, n)| *n)
        .unwrap_or("")
}

fn kind_of(field: &str) -> &'static str {
    match field {
        "talk" | "dialog" => "hold",
        _ => "tap",
    }
}

/// The defaults, as the page shows them.
pub fn defaults() -> Value {
    let mut out = Map::new();
    for (f, d, _) in FIELDS {
        out.insert(f.to_owned(), json!(d));
    }
    Value::Object(out)
}

fn is_key(t: &str) -> bool {
    Regex::new(r"^([A-Z]|[0-9]|F([1-9]|1[0-9]|2[0-4])|Space)$")
        .unwrap()
        .is_match(t)
}

fn is_mod(t: &str) -> bool {
    MODS.contains(&t)
}

fn is_fn(t: &str) -> bool {
    Regex::new(r"^F\d+$").unwrap().is_match(t)
}

fn sort_mods(list: &[String]) -> Vec<String> {
    let mut out = list.to_vec();
    out.sort_by_key(|k| {
        if is_mod(k) {
            MODS.iter().position(|m| m == k).unwrap_or(9)
        } else {
            9
        }
    });
    out
}

/// `{ keys, trigger, double }` or `{ error }`.
pub fn parse(str_: &str) -> Value {
    let tokens: Vec<String> = str_
        .split('+')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(|t| match t.to_lowercase().as_str() {
            "ctrl" | "control" => "Ctrl".to_owned(),
            "alt" => "Alt".to_owned(),
            "shift" | "maj" => "Shift".to_owned(),
            "win" | "windows" | "meta" => "Win".to_owned(),
            "space" | "espace" => "Space".to_owned(),
            _ => t.to_uppercase(),
        })
        .collect();
    if tokens.is_empty() {
        return json!({ "keys": [] });
    }
    for t in &tokens {
        if !is_mod(t) && !is_key(t) {
            return json!({ "error": "Touche non prise en charge : utilise Ctrl, Alt, Maj, Windows, une lettre, un chiffre, Espace ou F1 à F24." });
        }
    }
    let mut tokens = tokens;
    let mut double = false;
    if tokens.len() > 1 && tokens[tokens.len() - 1] == tokens[tokens.len() - 2] {
        double = true;
        tokens.pop();
    }
    let mut seen: Vec<&String> = Vec::new();
    for t in &tokens {
        if seen.contains(&t) {
            return json!({ "error": "Une touche est répétée : seule la dernière peut l'être, pour un double appui." });
        }
        seen.push(t);
    }
    let trigger = tokens.last().cloned().unwrap_or_default();
    json!({ "keys": tokens, "trigger": trigger, "double": double })
}

/// The canonical text of a parsed shortcut.
pub fn format(p: &Value) -> String {
    let keys: Vec<String> = p
        .get("keys")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    if keys.is_empty() {
        return String::new();
    }
    let double = p.get("double").and_then(Value::as_bool).unwrap_or(false);
    if !double {
        return sort_mods(&keys).join("+");
    }
    let trigger = p.get("trigger").and_then(Value::as_str).unwrap_or("");
    let held = sort_mods(
        &keys
            .into_iter()
            .filter(|k| k != trigger)
            .collect::<Vec<_>>(),
    );
    let mut parts = held;
    parts.push(trigger.to_owned());
    parts.push(trigger.to_owned());
    parts.join("+")
}

/// French error, or "" when the keys can be used for this kind of shortcut.
pub fn problem(kind: &str, p: &Value) -> String {
    problem_on(kind, p, NEEDS_KEY)
}

fn problem_on(kind: &str, p: &Value, needs_key: bool) -> String {
    if let Some(e) = p.get("error").and_then(Value::as_str) {
        return e.to_owned();
    }
    let keys: Vec<String> = p
        .get("keys")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    if keys.is_empty() {
        return if kind == "talk" {
            "Le raccourci pour dicter est obligatoire.".to_owned()
        } else {
            String::new()
        };
    }
    if p.get("double").and_then(Value::as_bool).unwrap_or(false) && kind_of(kind) == "hold" {
        return "Ce raccourci se maintient : appuie sur les touches ensemble, sans en répéter une."
            .to_owned();
    }
    if keys.len() > 4 {
        return "Quatre touches au maximum.".to_owned();
    }
    let plain: Vec<&String> = keys.iter().filter(|k| !is_mod(k)).collect();
    let mods: Vec<&String> = keys.iter().filter(|k| is_mod(k)).collect();
    if plain.len() > 1 {
        return "Une seule touche en plus de Ctrl, Alt, Maj ou Windows.".to_owned();
    }
    let space_ok = plain.first().map(|k| k.as_str()) == Some("Space")
        && mods.len() == 1
        && mods[0].as_str() != "Shift";
    if !plain.is_empty()
        && !is_fn(plain[0])
        && !space_ok
        && (mods.len() < 2 || !mods.iter().any(|m| m.as_str() != "Shift"))
    {
        return "Avec une lettre, un chiffre ou Espace, ajoute au moins deux touches parmi Ctrl, Alt, Maj et Windows : sinon le raccourci gênerait la frappe.".to_owned();
    }
    if plain.is_empty() && needs_key {
        return "Ajoute une lettre, un chiffre, Espace ou une touche F1 à F24 : ce système ne laisse pas Nemos prendre un raccourci fait seulement de Ctrl, Alt, Maj ou Windows.".to_owned();
    }
    if plain.is_empty() {
        let double = p.get("double").and_then(Value::as_bool).unwrap_or(false);
        if mods.len() < 2
            && !(double
                && mods.len() == 1
                && mods[0].as_str() != "Shift"
                && mods[0].as_str() != "Win")
        {
            return "Choisis au moins deux touches.".to_owned();
        }
        let mut sorted: Vec<String> = mods.iter().map(|m| (*m).clone()).collect();
        sorted.sort();
        let set = sorted.join("+");
        if set == "Alt+Ctrl" {
            return "Ctrl + Alt fait aussi AltGr : ajoute une autre touche.".to_owned();
        }
        if set == "Alt+Shift" || set == "Ctrl+Shift" {
            return "Alt + Maj et Ctrl + Maj changent la langue du clavier : choisis une autre combinaison.".to_owned();
        }
    }
    String::new()
}

fn set_of(p: &Value) -> String {
    let mut keys: Vec<String> = p
        .get("keys")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    keys.sort();
    keys.join("+")
}

/// First clash between two shortcuts, as `{ field, error }`, or nothing.
pub fn conflict(all: &Value, changed: &[String]) -> Value {
    let fields: Vec<&str> = FIELDS
        .iter()
        .map(|(f, ..)| *f)
        .filter(|f| {
            all.get(*f)
                .and_then(Value::as_str)
                .map(|s| !s.is_empty())
                .unwrap_or(false)
        })
        .collect();
    for i in 0..fields.len() {
        for j in 0..i {
            let fa = fields[i];
            let fb = fields[j];
            let a = parse(all.get(fa).and_then(Value::as_str).unwrap_or(""));
            let b = parse(all.get(fb).and_then(Value::as_str).unwrap_or(""));
            if set_of(&a) != set_of(&b) {
                continue;
            }
            let ka = kind_of(fa);
            let kb = kind_of(fb);
            let ad = a.get("double").and_then(Value::as_bool).unwrap_or(false);
            let bd = b.get("double").and_then(Value::as_bool).unwrap_or(false);
            if ka != kb && (ad || bd) {
                continue;
            }
            if ka == "tap" && kb == "tap" && ad != bd {
                continue;
            }
            let (mine, other) =
                if changed.contains(&fb.to_owned()) && !changed.contains(&fa.to_owned()) {
                    (fb, fa)
                } else {
                    (fa, fb)
                };
            return json!({ "field": mine, "error": format!("Ce raccourci est déjà pris par « {} ».", name_of(other)) });
        }
    }
    Value::Null
}

/// The saved shortcuts, normalized.
pub fn read(data_dir: &Path) -> Value {
    let saved: Value = std::fs::read_to_string(data_dir.join(FILE))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .unwrap_or_else(|| json!({}));
    let mut out = Map::new();
    for (f, d, _) in FIELDS {
        let v = saved.get(f).and_then(Value::as_str).unwrap_or(d);
        let p = parse(v);
        out.insert(
            f.to_owned(),
            json!(if problem(f, &p).is_empty() {
                format(&p)
            } else {
                d.to_owned()
            }),
        );
    }
    let mut out = Value::Object(out);
    // newer than the others: its default must not take keys the user already gave to one of them
    if saved.get(SELECTION).is_none() && conflict(&out, &[])["field"] == SELECTION {
        out[SELECTION] = json!("");
    }
    out
}

/// Saves some of the shortcuts; "" turns one off (except talk).
pub fn save(data_dir: &Path, patch: &Value) -> Value {
    let mut next = read(data_dir);
    for (f, _, _) in FIELDS {
        let Some(v) = patch.get(f).and_then(Value::as_str) else {
            continue;
        };
        let p = parse(v);
        let err = problem(f, &p);
        if !err.is_empty() {
            return json!({ "field": f, "error": err });
        }
        next[f] = json!(format(&p));
    }
    let changed: Vec<String> = patch
        .as_object()
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default();
    let c = conflict(&next, &changed);
    if !c.is_null() {
        return c;
    }
    let _ = std::fs::create_dir_all(data_dir);
    let text = serde_json::to_string_pretty(&next).unwrap_or_else(|_| "{}".to_owned());
    let file = data_dir.join(FILE);
    let tmp = data_dir.join(format!("{FILE}.tmp"));
    if std::fs::write(&tmp, &text).is_ok() {
        let _ = std::fs::rename(&tmp, &file);
    } else {
        let _ = std::fs::write(&file, &text);
    }
    json!({ "shortcuts": next })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("nemos-shortcuts-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn parses_and_formats() {
        let p = parse("ctrl + win");
        assert_eq!(format(&p), "Ctrl+Win");
        let p = parse("Win+Ctrl+Ctrl");
        assert_eq!(p["double"], true);
        assert_eq!(format(&p), "Win+Ctrl+Ctrl");
        assert!(parse("Ctrl+A+A+A").get("error").is_some());
        assert!(parse("Ctrl+é").get("error").is_some());
    }

    #[test]
    fn refuses_bad_combinations() {
        assert!(!problem("talk", &parse("")).is_empty());
        assert!(!problem("dialog", &parse("A")).is_empty());
        assert!(!problem("dialog", &parse("Ctrl+Alt")).is_empty());
        assert!(problem("dialog", &parse("Ctrl+Space")).is_empty());
        assert!(problem_on("talk", &parse("Ctrl+Win"), false).is_empty());
        assert!(problem_on("talk", &parse("Ctrl+Win"), true).contains("lettre"));
        assert!(problem_on("talk", &parse("Ctrl+Shift+Space"), true).is_empty());
    }

    #[test]
    fn the_defaults_are_allowed_and_do_not_clash() {
        let all = defaults();
        for (f, d, _) in FIELDS {
            assert_eq!(problem(f, &parse(d)), "", "{f}");
            assert_eq!(format(&parse(d)), d);
        }
        assert!(conflict(&all, &[]).is_null());
    }

    #[test]
    fn reads_saves_and_detects_a_conflict() {
        let d = dir("crud");
        let r = read(&d);
        assert_eq!(r, defaults());
        let r = save(&d, &json!({ "talk": "Ctrl+Alt+K" }));
        assert_eq!(r["shortcuts"]["talk"], "Ctrl+Alt+K");
        assert_eq!(read(&d)["talk"], "Ctrl+Alt+K");
        let r = save(&d, &json!({ "dialog": "Ctrl+Alt+K" }));
        assert_eq!(r["field"], "dialog");
        assert!(r["error"].as_str().unwrap().contains("Dictée"));
        assert!(save(&d, &json!({ "talk": "A" }))["error"].is_string());
    }

    #[test]
    fn the_selection_shortcut_leaves_the_keys_already_taken() {
        let d = dir("selection");
        let own = json!({ "dialog": defaults()[SELECTION] });
        std::fs::write(d.join(FILE), own.to_string()).unwrap();
        assert_eq!(read(&d)[SELECTION], "");
        // and the other shortcuts can still be saved
        assert!(save(&d, &json!({ "talk": "Ctrl+Alt+K" }))["error"].is_null());
        assert_eq!(
            read(&dir("selection-new"))[SELECTION],
            defaults()[SELECTION]
        );
    }

    #[test]
    fn an_old_file_with_the_assistant_shortcut_still_reads() {
        let d = dir("old-assistant");
        std::fs::write(
            d.join(FILE),
            r#"{ "talk": "Ctrl+Alt+K", "assistant": "Alt+Win", "dialog": "Ctrl+Space" }"#,
        )
        .unwrap();
        let r = read(&d);
        assert!(r.get("assistant").is_none());
        assert_eq!(r["talk"], "Ctrl+Alt+K");
        // saving writes the file again without it, and Alt + Windows is free for another shortcut
        let r = save(&d, &json!({ "assistant": "Alt+Win" }));
        assert!(r["shortcuts"].get("assistant").is_none());
        let text = std::fs::read_to_string(d.join(FILE)).unwrap();
        assert!(!text.contains("assistant"));
    }
}
