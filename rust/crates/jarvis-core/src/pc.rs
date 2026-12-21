// The computer tools only the desktop host can run (#162): print, read the window or the clipboard, list the
// buttons (#525), guide (#526), type and click. This side checks what is asked and writes the card; the host
// (jarvis-tauri, actions.rs) checks the window again and acts. Port of the launcher part of local-tools.js.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tokio::sync::oneshot;

use crate::gesture::class_of_gesture;
use crate::local_tools::{
    clip, doc_ext, find_app, never, never_app, norm, proc_name, resolve_path, str_arg, KEYS,
    NOT_YET,
};
use crate::recorder;

const NOT_ALLOWED: &str = "Indique une appli autorisée (Réglages > Contrôle de l'ordinateur) : Jarvis n'agit que dans celles-là.";
const OLD_NUMBER: &str =
    "Ce numéro ne correspond plus à un bouton : redemande la liste des boutons.";
/// How long the numbers of a list of buttons stay usable.
const LIST_AGE: Duration = Duration::from_secs(5 * 60);

// ---- the link with the host ----

static WAITS: LazyLock<Mutex<HashMap<String, oneshot::Sender<Value>>>> =
    LazyLock::new(Mutex::default);

async fn call(cmd: &str, order: &Value, timeout: Duration) -> Value {
    if !recorder::recorder_ready() {
        return json!({ "error": "Jarvis.exe (l'icône près de l'horloge) doit être lancé pour cette action. Relance Jarvis depuis le menu Démarrer." });
    }
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed).to_string();
    let (tx, rx) = oneshot::channel();
    WAITS.lock().unwrap().insert(id.clone(), tx);
    let mut msg = order.clone();
    msg["cmd"] = json!(cmd);
    msg["id"] = json!(id);
    recorder::send_recorder(&msg);
    match tokio::time::timeout(timeout, rx).await {
        Ok(Ok(r)) => r,
        _ => {
            WAITS.lock().unwrap().remove(&id);
            json!({ "error": "Jarvis.exe ne répond pas : l'action n'a pas pu se faire." })
        }
    }
}

/// The host's answer to an order.
pub fn result(b: Value) {
    let id = b.get("id").and_then(Value::as_str).unwrap_or("");
    let waiting = WAITS.lock().unwrap().remove(id);
    if let Some(tx) = waiting {
        let _ = tx.send(b);
    }
}

/// Emergency stop: the host lets go, and nobody waits for it any more.
pub fn stop() {
    recorder::send_recorder(&json!({ "cmd": "act-stop" }));
    for (_, tx) in WAITS.lock().unwrap().drain() {
        let _ = tx.send(json!({ "error": "Action arrêtée (arrêt d'urgence)." }));
    }
}

// ---- the last list of buttons ----

struct Controls {
    id: String,
    app: String,
    at: Instant,
    items: Vec<(u64, String, String)>, // number, kind, name
}

static CONTROLS: Mutex<Option<Controls>> = Mutex::new(None);

fn kind_name(kind: &str) -> &'static str {
    match kind {
        "menu" => "menu",
        "tab" => "onglet",
        "item" => "élément",
        "link" => "lien",
        "check" => "case à cocher",
        "radio" => "choix",
        "combo" => "liste",
        "edit" => "champ",
        "document" => "zone de texte",
        _ => "bouton",
    }
}

fn is_field(kind: &str) -> bool {
    matches!(kind, "edit" | "document" | "combo")
}

/// The number the model gave ("numero": 4 or "4"), 0 without one.
fn number_of(args: &Value) -> u64 {
    let v = args.get("numero").or_else(|| args.get("number"));
    v.and_then(|v| v.as_u64().or_else(|| v.as_str()?.trim().parse().ok()))
        .filter(|n| (1..=500).contains(n))
        .unwrap_or(0)
}

/// (list id, app, kind, name) of a number of the last list, while it is recent.
fn listed(n: u64) -> Option<(String, String, String, String)> {
    let guard = CONTROLS.lock().unwrap();
    let c = guard.as_ref().filter(|c| c.at.elapsed() < LIST_AGE)?;
    let (_, kind, name) = c.items.iter().find(|x| x.0 == n)?;
    Some((c.id.clone(), c.app.clone(), kind.clone(), name.clone()))
}

fn keep_list(r: &Value) -> Value {
    let text = |v: &Value, k: &str, n: usize| {
        let s = v.get(k).and_then(Value::as_str).unwrap_or("");
        clip(&s.split_whitespace().collect::<Vec<_>>().join(" "), n)
    };
    let items: Vec<(u64, String, String)> = r
        .get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(200)
        .filter_map(|x| {
            Some((
                x.get("n")?.as_u64()?,
                text(x, "kind", 20),
                text(x, "name", 120),
            ))
        })
        .collect();
    let lines: Vec<String> = items
        .iter()
        .map(|(n, kind, name)| {
            let name = if name.is_empty() { "(sans nom)" } else { name };
            format!("{n}. {} {name}", kind_name(kind))
        })
        .collect();
    let app = text(r, "app", 60).to_lowercase();
    let out = json!({
        "ok": true, "title": text(r, "title", 200), "app": app,
        "text": if lines.is_empty() { "(aucun bouton lisible dans cette fenêtre)".to_owned() } else { lines.join("\n") },
    });
    *CONTROLS.lock().unwrap() = Some(Controls {
        id: text(r, "list", 60),
        app,
        at: Instant::now(),
        items,
    });
    out
}

// ---- plans ----

fn error(e: impl Into<String>) -> Value {
    json!({ "error": e.into() })
}

fn apps(s: &Value) -> Vec<Value> {
    s.get("apps")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn field<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

/// The programs of the "Never" list.
fn never_procs(s: &Value) -> Vec<String> {
    let listed = s.get("never").and_then(Value::as_array);
    listed
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|e| !Path::new(e).is_absolute())
        .map(norm)
        .chain(
            apps(s)
                .iter()
                .filter(|a| never_app(a, s))
                .map(|a| proc_name(field(a, "exe"))),
        )
        .collect()
}

/// What the user will read on the card, and `_cmd` / `_order` for the host. `families` and "enabled" are already checked.
pub fn plan(tool: &str, args: &Value, s: &Value) -> Value {
    if !cfg!(windows) {
        return error(NOT_YET);
    }
    match tool {
        "pc-imprimer" => plan_print(args, s),
        "pc-lire-ecran" => json!({
            "summary": "Lire le texte de la fenêtre active", "target": "fenêtre active", "read": true,
            "_cmd": "act-read", "_order": {},
        }),
        "pc-presse-papiers" => json!({
            "summary": "Lire le presse-papiers", "target": "presse-papiers", "read": true,
            "_cmd": "act-clipboard", "_order": {},
        }),
        "pc-boutons" | "pc-guide" => {
            let named = str_arg(args, &["app", "appli", "application"]);
            let app = find_app(&named, s);
            if !named.is_empty() && app.is_none() {
                return error(NOT_ALLOWED);
            }
            if let Some(a) = app.as_ref().filter(|a| never_app(a, s)) {
                return error(never(field(a, "name")));
            }
            let name = app.as_ref().map(|a| field(a, "name").to_owned());
            let order = json!({
                "app": app.map(|a| proc_name(field(&a, "exe"))).unwrap_or_default(),
                "never": never_procs(s),
            });
            if tool == "pc-guide" {
                return plan_guide(args, order, name);
            }
            json!({
                "summary": match &name {
                    Some(n) => format!("Lister les boutons de « {n} »"),
                    None => "Lister les boutons de la fenêtre active".to_owned(),
                },
                "target": name.unwrap_or_else(|| "fenêtre active".to_owned()), "read": true,
                "_cmd": "act-controls", "_order": order,
            })
        }
        "pc-clavier" => plan_input(args, s),
        "pc-fenetre" => plan_window(args),
        _ => error("Action inconnue."),
    }
}

fn plan_print(args: &Value, s: &Value) -> Value {
    let folders: Vec<String> = s
        .get("folders")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|f| f.as_str().map(str::to_owned))
        .collect();
    let wanted = str_arg(args, &["fichier", "file", "chemin", "cible"]);
    let Some(p) = resolve_path(&wanted, &folders).filter(|p| Path::new(p).is_file()) else {
        return error("Je ne trouve pas ce document dans tes dossiers autorisés.");
    };
    if !doc_ext(&p) {
        return error("Jarvis n'imprime que des documents (PDF, Word, Excel, images…).");
    }
    let copies = args.get("copies");
    let copies = copies
        .and_then(|v| v.as_u64().or_else(|| v.as_str()?.trim().parse().ok()))
        .unwrap_or(1)
        .clamp(1, 5);
    let printer = clip(&str_arg(args, &["imprimante", "printer"]), 120).replace(['"', '\0'], "");
    let on = if printer.is_empty() {
        "l'imprimante par défaut"
    } else {
        &printer
    };
    let name = Path::new(&p).file_name().unwrap_or_default();
    json!({
        "summary": format!("Imprimer « {} » sur {on}, {copies} exemplaire{}", name.to_string_lossy(), if copies > 1 { "s" } else { "" }),
        "target": format!("{p}{} ×{copies}", if printer.is_empty() { String::new() } else { format!(" → {printer}") }),
        "_cmd": "act-print", "_order": { "file": p, "printer": printer, "copies": copies },
    })
}

fn plan_guide(args: &Value, mut order: Value, app: Option<String>) -> Value {
    let raw = args.get("etapes").or_else(|| args.get("steps"));
    let raw = raw.and_then(Value::as_array).cloned().unwrap_or_default();
    if raw.is_empty() || raw.len() > 8 {
        return error("Un guide a de 1 à 8 étapes.");
    }
    let (mut steps, mut list) = (Vec::new(), String::new());
    for x in &raw {
        let n = number_of(x);
        let mut control = clip(&str_arg(x, &["controle", "control"]), 120);
        let item = listed(n);
        if n > 0 && item.is_none() && control.is_empty() {
            return error(OLD_NUMBER);
        }
        let n = if item.is_some() { n } else { 0 };
        if let Some((id, _, _, name)) = item {
            list = id;
            control = name;
        }
        if n == 0 && control.is_empty() {
            return error("Il manque le nom du bouton à montrer.");
        }
        let mut text = clip(&str_arg(x, &["texte", "text"]), 160);
        if text.is_empty() {
            text = format!("Clique sur « {control} »");
        }
        steps.push(json!({ "control": control, "n": n, "text": text }));
    }
    let more = args.get("suite") == Some(&json!(true));
    let summary: Vec<String> = steps
        .iter()
        .enumerate()
        .map(|(i, x)| format!("{}. {}", i + 1, field(x, "text")))
        .collect();
    order["list"] = json!(list);
    order["of"] = json!(if more { 0 } else { steps.len() });
    order["steps"] = json!(steps);
    json!({
        "summary": summary.join("\n"),
        "target": format!("{} ({} étapes)", app.unwrap_or_else(|| "fenêtre active".to_owned()), summary.len()),
        "cls": "read", "guide": true, "_more": more,
        "_cmd": "act-guide", "_order": order,
    })
}

fn plan_input(args: &Value, s: &Value) -> Value {
    // a number belongs to the window it was listed in; "active" is a simple order without AI (#528)
    let n = number_of(args);
    let item = listed(n);
    if n > 0 && item.is_none() {
        return error(OLD_NUMBER);
    }
    let active = field(args, "fenetre") == "active";
    let app = if active {
        Some(json!({ "name": "la fenêtre active", "exe": "" }))
    } else if let Some((_, app, _, _)) = &item {
        let found = apps(s)
            .into_iter()
            .find(|a| proc_name(field(a, "exe")) == *app);
        if found.is_none() {
            return error(format!("« {app} » n'est pas une appli autorisée : ajoute-la dans Réglages > Contrôle de l'ordinateur."));
        }
        found
    } else {
        find_app(&str_arg(args, &["app", "appli", "application"]), s)
    };
    let Some(app) = app else {
        return error(NOT_ALLOWED);
    };
    let name = field(&app, "name");
    if never_app(&app, s) {
        return error(never(name));
    }
    let op = norm(&str_arg(args, &["action", "op"])).replace(' ', "");
    // as typed: str_arg would trim it
    let text = args.get("texte").or_else(|| args.get("text"));
    let text = text.and_then(Value::as_str).unwrap_or("");
    let key = norm(&str_arg(args, &["touche", "key"]))
        .replace(' ', "")
        .replace("enter", "entree")
        .replace("escape", "echap");
    let control = match &item {
        Some((_, _, kind, name)) => {
            if op == "remplir" && !is_field(kind) {
                return error("Ce numéro est un bouton, pas un champ.");
            }
            if op == "cliquer" && is_field(kind) {
                return error("Ce numéro est un champ, pas un bouton.");
            }
            name.clone()
        }
        None => clip(
            &str_arg(args, &["controle", "control", "bouton", "champ"]),
            120,
        ),
    };
    let shown = if control.is_empty() {
        format!("bouton sans nom n° {n}")
    } else {
        control.clone()
    };
    let up = norm(&str_arg(args, &["sens", "direction"])) == "haut";
    let dir = if up { "haut" } else { "bas" };
    let inside = if active {
        String::new()
    } else {
        format!(" dans « {name} »")
    };
    let text_ok = !text.is_empty() && text.chars().count() <= 2000;
    let no_control = control.is_empty() && item.is_none();
    let summary = match op.as_str() {
        "ecrire" if !text_ok => {
            return error("Le texte à écrire est vide ou trop long (2 000 caractères au plus).")
        }
        "ecrire" => format!("Écrire dans « {name} » : « {text} »"),
        "touche" if !KEYS.contains(&key.as_str()) => {
            return error(format!(
                "Touche non autorisée. Touches possibles : {}.",
                KEYS.join(", ")
            ))
        }
        "touche" => format!("Appuyer sur {key}{inside}"),
        "defiler" => format!("Faire défiler vers le {dir}{inside}"),
        "cliquer" if no_control => return error("Il manque le nom du bouton à cliquer."),
        "cliquer" => format!("Cliquer sur « {shown} » dans « {name} »"),
        "remplir" if no_control || !text_ok => {
            return error("Il manque le champ ou le texte à y mettre.")
        }
        "remplir" => format!("Remplir le champ « {shown} » de « {name} » avec « {text} »"),
        _ => return error("Action de clavier inconnue."),
    };
    let cls = class_of_gesture(&op, &key, text, &control);
    let mut target = format!("{name} · {op}");
    for part in [&control, &key] {
        if !part.is_empty() {
            target += &format!(" · {part}");
        }
    }
    if !text.is_empty() {
        target += &format!(" · texte ({} caractères)", text.chars().count());
    }
    let mut order = json!({
        "app": if active { String::new() } else { proc_name(field(&app, "exe")) },
        "op": op, "text": text, "key": key, "control": control, "dir": dir,
    });
    if let Some((id, ..)) = item {
        order["list"] = json!(id);
        order["n"] = json!(n);
    }
    if active {
        let allowed: Vec<String> = apps(s)
            .iter()
            .filter(|a| !never_app(a, s))
            .map(|a| proc_name(field(a, "exe")))
            .collect();
        order["active"] = json!(true);
        order["allowed"] = json!(allowed);
    }
    json!({ "summary": summary, "target": target, "sensitive": cls == "risky", "cls": cls, "_cmd": "act-input", "_order": order })
}

/// The Assistant types its draft in the window Ctrl + click captured (#251): never one the model names.
fn plan_window(args: &Value) -> Value {
    let Some(w) = crate::window_context::get().filter(|w| !field(w, "hwnd").is_empty()) else {
        return error("Aucune fenêtre capturée : fais Ctrl + clic sur la petite sphère depuis la fenêtre voulue.");
    };
    let text = args.get("texte").or_else(|| args.get("text"));
    let text = text.and_then(Value::as_str).unwrap_or("");
    let len = text.chars().count();
    if text.trim().is_empty() || len > 5000 {
        return error("Le texte à écrire est vide ou trop long (5 000 caractères au plus).");
    }
    let app = field(&w, "app").to_lowercase();
    let or = |a: &str, b: &str| {
        if a.is_empty() {
            b.to_owned()
        } else {
            a.to_owned()
        }
    };
    json!({
        "summary": format!("Écrire dans « {} » : « {text} »", or(field(&w, "title"), &or(&app, "fenêtre"))),
        "target": format!("{} · texte ({len} caractères)", or(&app, "fenêtre")),
        "sensitive": true,
        "_cmd": "act-window", "_order": { "hwnd": field(&w, "hwnd"), "app": app, "text": text },
    })
}

/// Sends a plan to the host.
pub async fn run(p: &Value) -> Value {
    if p.get("error").is_some() {
        return p.clone();
    }
    let (cmd, order) = (field(p, "_cmd"), &p["_order"]);
    let secs = match cmd {
        "act-print" => 60,
        "act-guide" => 20 * 60,
        _ => 20,
    };
    let timeout = Duration::from_secs(secs);
    let r = call(cmd, order, timeout).await;
    if r.get("error").is_none() {
        return match cmd {
            "act-controls" => keep_list(&r),
            "act-guide" if p["_more"] == json!(true) => {
                let mut r = r;
                r["again"] = json!(true);
                r
            }
            _ => r,
        };
    }
    let near: Vec<&str> = r
        .get("near")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    // not there under that exact name: the only one close to it will do, unless it is more sensitive than what was accepted
    if let [only] = near[..] {
        let risky = class_of_gesture(field(order, "op"), "", "", only) == "risky";
        if p["cls"] == "risky" || !risky {
            let mut order = order.clone();
            order["control"] = json!(only);
            return call(cmd, &order, timeout).await;
        }
    }
    if near.is_empty() {
        return r;
    }
    error(format!(
        "Je ne trouve pas exactement « {} ». Il y a : {}.",
        field(order, "control"),
        near[..near.len().min(5)].join(", ")
    ))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    fn settings() -> Value {
        json!({ "apps": [{ "name": "Bloc-notes", "exe": "notepad.exe" }, { "name": "Excel", "exe": "excel.exe" }], "never": ["excel"], "folders": [] })
    }

    #[test]
    fn a_gesture_needs_an_allowed_app_and_says_when_it_is_sensitive() {
        let s = settings();
        let click = |app: &str, control: &str| {
            plan(
                "pc-clavier",
                &json!({ "app": app, "action": "cliquer", "controle": control }),
                &s,
            )
        };
        assert_eq!(click("Bloc-notes", "Envoyer")["cls"], "risky");
        assert_eq!(click("Bloc-notes", "Police")["cls"], "other");
        assert_eq!(click("Bloc-notes", "Police")["_order"]["app"], "notepad");
        assert!(click("Excel", "Police")["error"]
            .as_str()
            .unwrap()
            .contains("Jamais"));
        assert_eq!(click("Word", "Police")["error"], NOT_ALLOWED);
        let key = json!({ "app": "Bloc-notes", "action": "touche", "touche": "alt+f4" });
        assert!(plan("pc-clavier", &key, &s).get("error").is_some());
    }

    #[test]
    fn a_number_is_the_button_that_was_listed() {
        let items = json!([{ "n": 1, "kind": "button", "name": "Supprimer" }, { "n": 2, "kind": "edit", "name": "Nom" }]);
        let r = keep_list(&json!({ "list": "L", "app": "Notepad", "items": items }));
        assert_eq!(r["text"], "1. bouton Supprimer\n2. champ Nom");
        let click = |n: Value| {
            let args = json!({ "action": "cliquer", "numero": n });
            plan("pc-clavier", &args, &settings())
        };
        assert_eq!(click(json!("1"))["cls"], "risky");
        assert_eq!(click(json!(1))["_order"]["list"], "L");
        assert!(click(json!(2)).get("error").is_some());
        assert_eq!(click(json!(9))["error"], OLD_NUMBER);
        let guide = plan(
            "pc-guide",
            &json!({ "etapes": [{ "numero": 1 }] }),
            &settings(),
        );
        assert_eq!(guide["summary"], "1. Clique sur « Supprimer »");
    }
}
