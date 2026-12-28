// The user's tools (tools.js): the Dialogue, the Assistant and the agents may propose an action with
// a connected service, the model only writes a [[OUTIL: …]] tag and nothing happens before the user
// confirms. The catalogue is built from the connectors (connectors-store.js) plus a Brevo key; the
// tools become connectors (#545), so outils.json only keeps the Brevo sender and legacy entries.

use std::collections::HashSet;
use std::path::Path;

use regex::Regex;
use serde_json::{json, Map, Value};
use unicode_normalization::UnicodeNormalization;

use crate::connectors;
use crate::keys::{read_keys, remove_key, save_key};

/// The sentence shown to the model for each kind, when the user gave no description of their own.
pub const CHAT_FIELDS: &str = "text (le message à publier, en texte simple)";
pub const KINDS: &[(&str, &str, &str, &str)] = &[
    // kind, label, fields, use
    ("slack", "Slack : publier un message", CHAT_FIELDS, "publier un message dans un canal Slack"),
    ("discord", "Discord : publier un message", CHAT_FIELDS, "publier un message dans un salon Discord"),
    ("teams", "Teams : publier un message", CHAT_FIELDS, "publier un message dans un canal Microsoft Teams"),
    ("gchat", "Google Chat : publier un message", CHAT_FIELDS, "publier un message dans un espace Google Chat"),
    ("smtp-email", "E-mail : envoyer depuis ta messagerie", "to (adresse(s) e-mail du destinataire, séparées par des virgules), cc (copie, facultatif), subject (objet), text (le message, en texte simple)", "envoyer un e-mail depuis la boîte mail de l'utilisateur"),
    ("notion-task", "Notion : créer une tâche", "title (titre court de la tâche), due (échéance au format AAAA-MM-JJ, facultatif), description (détail, facultatif)", "créer une tâche dans la base de tâches Notion"),
    ("webhook", "Webhook (n8n, Make, Zapier…)", "", ""),
    ("brevo-email", "Brevo : envoyer un e-mail", "to (adresse e-mail du destinataire), subject (objet), text (le message, en texte simple)", "envoyer un e-mail avec Brevo"),
    ("brevo-contact", "Brevo : ajouter un contact", "email, firstName (prénom), lastName (nom), listId (numéro de liste, facultatif)", "ajouter un contact dans Brevo"),
];

fn kind_label(kind: &str) -> &'static str {
    KINDS
        .iter()
        .find(|(k, ..)| *k == kind)
        .map(|(_, l, ..)| *l)
        .unwrap_or("")
}

/// `{ tools: [...], brevo: {...} }`, a missing or damaged file reading as empty.
fn read(data_dir: &Path) -> Value {
    let mut tools: Vec<Value> = Vec::new();
    let mut brevo = Map::new();
    if let Ok(text) = std::fs::read_to_string(data_dir.join("outils.json")) {
        if let Ok(v) = serde_json::from_str::<Value>(&text) {
            if let Some(a) = v.get("tools").and_then(Value::as_array) {
                tools = a.clone();
            }
            if let Some(b) = v.get("brevo").and_then(Value::as_object) {
                brevo = b.clone();
            }
        }
    }
    json!({ "tools": tools, "brevo": Value::Object(brevo) })
}

fn write(data_dir: &Path, d: &Value) {
    let path = data_dir.join("outils.json");
    let _ = std::fs::create_dir_all(data_dir);
    if let Ok(text) = serde_json::to_string_pretty(d) {
        let _ = std::fs::write(&path, text);
    }
}

/// The secret name a legacy tool's web address was kept under.
fn key_name(id: &str) -> String {
    let up = id.to_uppercase();
    let cleaned: String = up
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    format!("OUTIL_{cleaned}_URL")
}

/// Before #545 a service had to be added twice; the legacy tools become connectors.
pub fn migrate(data_dir: &Path) {
    let tools = read(data_dir)
        .get("tools")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for t in tools {
        let kind = t.get("kind").and_then(Value::as_str).unwrap_or("");
        let url = connectors::CHAT.contains(&kind) || kind == "webhook";
        let mut ok = false;
        if url {
            let id = t.get("id").and_then(Value::as_str).unwrap_or("");
            let u = read_keys(data_dir)
                .get(&key_name(id))
                .cloned()
                .unwrap_or_default();
            ok = u.is_empty()
                || connectors::adopt(
                    data_dir,
                    kind,
                    t.get("name").and_then(Value::as_str).unwrap_or(""),
                    t.get("description").and_then(Value::as_str).unwrap_or(""),
                    t.get("method").and_then(Value::as_str).unwrap_or(""),
                    &u,
                );
        } else if kind == "smtp-email" || kind == "notion-task" {
            ok = t
                .get("description")
                .and_then(Value::as_str)
                .map(str::is_empty)
                .unwrap_or(true);
        }
        if !ok {
            continue;
        }
        let mut d = read(data_dir);
        if let Some(arr) = d.get_mut("tools").and_then(Value::as_array_mut) {
            arr.retain(|x| x.get("id") != t.get("id"));
        }
        write(data_dir, &d);
        if url {
            let _ = remove_key(
                data_dir,
                &key_name(t.get("id").and_then(Value::as_str).unwrap_or("")),
            );
        }
    }
}

/// A stable id fragment built from a connector's name.
fn slug(s: &str) -> String {
    let lower = s.to_lowercase();
    let decomposed: String = lower.nfd().collect();
    let stripped: String = decomposed
        .chars()
        .filter(|c| !('\u{0300}'..='\u{036f}').contains(c))
        .collect();
    let mut out = String::new();
    let mut last_dash = false;
    for c in stripped.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
            last_dash = false;
        } else if !out.is_empty() && !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    let out = out.trim_end_matches('-');
    let cut: String = out.chars().take(24).collect();
    let cut = cut.trim_end_matches('-').to_string();
    if cut.is_empty() {
        "service".to_owned()
    } else {
        cut
    }
}

fn push_tool(out: &mut Vec<Value>, ids: &mut HashSet<String>, mut t: Value) {
    let base = t.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
    let mut id = base.clone();
    let mut n = 2;
    while ids.contains(&id) {
        id = format!("{base}-{n}");
        n += 1;
    }
    ids.insert(id.clone());
    if let Some(o) = t.as_object_mut() {
        o.insert("id".into(), Value::String(id));
    }
    out.push(t);
}

/// What the Dialogue, the Assistant and the agents can do: nothing to add by hand.
pub fn usable(data_dir: &Path) -> Vec<Value> {
    let d = read(data_dir);
    let tools = d
        .get("tools")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let said = |kind: &str| -> String {
        tools
            .iter()
            .find(|t| {
                t.get("kind").and_then(Value::as_str) == Some(kind)
                    && t.get("description")
                        .and_then(Value::as_str)
                        .map(|s| !s.is_empty())
                        .unwrap_or(false)
            })
            .and_then(|t| t.get("description").and_then(Value::as_str))
            .unwrap_or("")
            .to_owned()
    };
    let mut out: Vec<Value> = Vec::new();
    let mut ids: HashSet<String> = HashSet::new();
    for c in connectors::list(data_dir) {
        let ctype = c.get("type").and_then(Value::as_str).unwrap_or("");
        let skip = match ctype {
            "email" => !c.get("ready").and_then(Value::as_bool).unwrap_or(false),
            "notion" => !c.get("tasks").and_then(Value::as_bool).unwrap_or(false),
            // only for a meeting's tasks, from its Send menu
            "todoist" | "things" => true,
            _ => !c.get("ready").and_then(Value::as_bool).unwrap_or(false),
        };
        if skip {
            continue;
        }
        let kind = match ctype {
            "email" => "smtp-email",
            "notion" => "notion-task",
            other => other,
        };
        let name = c
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let description = c
            .get("description")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| said(kind));
        push_tool(
            &mut out,
            &mut ids,
            json!({
                "id": format!("service-{}", slug(&name)),
                "name": name,
                "kind": kind,
                "description": description,
                "connector": c.get("id").cloned().unwrap_or(Value::Null),
            }),
        );
    }
    if read_keys(data_dir).contains_key("BREVO_API_KEY") {
        for kind in ["brevo-email", "brevo-contact"] {
            let mine: Vec<Value> = tools
                .iter()
                .filter(|t| t.get("kind").and_then(Value::as_str) == Some(kind))
                .cloned()
                .collect();
            if mine.is_empty() {
                push_tool(
                    &mut out,
                    &mut ids,
                    json!({ "id": kind, "name": kind_label(kind), "kind": kind, "description": "" }),
                );
            } else {
                for t in mine {
                    push_tool(
                        &mut out,
                        &mut ids,
                        json!({
                            "id": t.get("id").cloned().unwrap_or(Value::Null),
                            "name": t.get("name").cloned().unwrap_or(Value::Null),
                            "kind": kind,
                            "description": t.get("description").cloned().unwrap_or(json!("")),
                        }),
                    );
                }
            }
        }
    }
    out
}

/// The catalogue plus the Brevo sender settings.
pub fn list(data_dir: &Path) -> Value {
    let d = read(data_dir);
    let brevo = d.get("brevo").cloned().unwrap_or_else(|| json!({}));
    json!({
        "tools": usable(data_dir),
        "brevo": {
            "hasKey": read_keys(data_dir).contains_key("BREVO_API_KEY"),
            "senderEmail": brevo.get("senderEmail").and_then(Value::as_str).unwrap_or(""),
            "senderName": brevo.get("senderName").and_then(Value::as_str).unwrap_or(""),
        },
    })
}

fn email_ok(e: &str) -> bool {
    Regex::new(r"^[^\s@]+@[^\s@]+\.[^\s@]+$")
        .unwrap()
        .is_match(e)
}

/// Save the Brevo key and the sender; a bad key or address is refused with the same sentence.
pub fn set_brevo(data_dir: &Path, body: &Value) -> Result<Value, String> {
    let mut d = read(data_dir);
    if let Some(k) = body.get("key").and_then(Value::as_str) {
        let k = k.trim();
        if !k.is_empty() {
            if !Regex::new(r"^xkeysib-[A-Za-z0-9-]{20,}$")
                .unwrap()
                .is_match(k)
            {
                return Err(
                    "Une clé API Brevo commence par « xkeysib- » (Brevo → SMTP & API → Clés API)."
                        .to_owned(),
                );
            }
            save_key(data_dir, "BREVO_API_KEY", k)?;
        }
    }
    if !d.get("brevo").map(Value::is_object).unwrap_or(false) {
        if let Some(o) = d.as_object_mut() {
            o.insert("brevo".into(), json!({}));
        }
    }
    if let Some(e) = body.get("senderEmail").and_then(Value::as_str) {
        let e = e.trim();
        if !e.is_empty() && !email_ok(e) {
            return Err("L'adresse d'expéditeur n'est pas valide.".to_owned());
        }
        if let Some(b) = d.get_mut("brevo").and_then(Value::as_object_mut) {
            b.insert("senderEmail".into(), Value::String(e.to_owned()));
        }
    }
    if let Some(n) = body.get("senderName").and_then(Value::as_str) {
        let n: String = n.trim().chars().take(80).collect();
        if let Some(b) = d.get_mut("brevo").and_then(Value::as_object_mut) {
            b.insert("senderName".into(), Value::String(n));
        }
    }
    write(data_dir, &d);
    Ok(json!({ "ok": true }))
}

/// "Débrancher" Brevo: the key goes away and so do its two tools.
pub fn remove_brevo(data_dir: &Path) -> Value {
    let mut d = read(data_dir);
    if let Some(o) = d.as_object_mut() {
        o.insert("brevo".into(), json!({}));
        if let Some(arr) = o.get_mut("tools").and_then(Value::as_array_mut) {
            arr.retain(|t| {
                !t.get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .starts_with("brevo-")
            });
        }
    }
    write(data_dir, &d);
    if let Err(e) = remove_key(data_dir, "BREVO_API_KEY") {
        return json!({ "error": e });
    }
    json!({ "ok": true })
}

/// Run a confirmed tool.
pub async fn run(data_dir: &Path, id: &str, args: &Value) -> Value {
    if id.starts_with("mcp-") {
        return crate::mcp::call(data_dir, id, args).await;
    }
    let tools = usable(data_dir);
    let Some(t) = tools
        .iter()
        .find(|t| t.get("id").and_then(Value::as_str) == Some(id))
    else {
        return json!({ "error": "Cet outil n'existe plus." });
    };
    let kind = t.get("kind").and_then(Value::as_str).unwrap_or("");
    let args = if args.is_object() {
        args.clone()
    } else {
        json!({})
    };
    let connector = t
        .get("connector")
        .and_then(Value::as_str)
        .and_then(|cid| connectors::full(data_dir, cid));
    if kind == "webhook" {
        let c = connector.unwrap_or_else(|| json!({}));
        return connectors::post_webhook(
            c.get("url").and_then(Value::as_str).unwrap_or(""),
            c.get("method").and_then(Value::as_str).unwrap_or("POST"),
            &args,
        )
        .await;
    }
    if connectors::CHAT.contains(&kind) {
        let c = connector.unwrap_or_else(|| json!({}));
        return connectors::post_chat(
            kind,
            c.get("url").and_then(Value::as_str).unwrap_or(""),
            &connectors::chat_text(&args),
            "Recrée-la et colle-la dans le connecteur.",
        )
        .await;
    }
    if kind == "smtp-email" {
        let c = connector.unwrap_or_else(|| json!({}));
        let text = args
            .get("text")
            .or_else(|| args.get("message"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let password = c.get("password").and_then(Value::as_str).unwrap_or("");
        let to = args
            .get("to")
            .cloned()
            .unwrap_or_else(|| args.get("email").cloned().unwrap_or_else(|| json!("")));
        let cc = args.get("cc").cloned().unwrap_or_else(|| json!(""));
        let subject = args.get("subject").and_then(Value::as_str).unwrap_or("");
        return crate::mailer::send(&c, password, &to, &cc, subject, &text_to_html(text)).await;
    }
    if kind == "notion-task" {
        let title = args
            .get("title")
            .or_else(|| args.get("titre"))
            .or_else(|| args.get("text"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned();
        if title.is_empty() {
            return json!({ "error": "Il manque le titre de la tâche." });
        }
        let c = connector.unwrap_or_else(|| json!({}));
        let tasks = json!([{
            "title": title,
            "due": args.get("due").and_then(Value::as_str).unwrap_or(""),
            "description": args.get("description").and_then(Value::as_str).unwrap_or(""),
        }]);
        return match crate::notion::create_tasks(data_dir, &c, &tasks, &json!({}), "").await {
            Ok(_) => {
                json!({ "ok": true, "message": format!("Tâche « {} » créée dans Notion.", title.chars().take(120).collect::<String>()) })
            }
            Err(e) => json!({ "error": e }),
        };
    }
    let Some(key) = read_keys(data_dir).get("BREVO_API_KEY").cloned() else {
        return json!({ "error": "Cet outil n'existe plus." });
    };
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
    {
        Ok(c) => c,
        Err(_) => {
            return json!({ "error": "Impossible de joindre l'outil (vérifie ta connexion)." })
        }
    };
    if kind == "brevo-email" {
        let to = args
            .get("to")
            .or_else(|| args.get("email"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned();
        if !email_ok(&to) {
            return json!({ "error": "Adresse du destinataire invalide." });
        }
        let d = read(data_dir);
        let sender = d
            .get("brevo")
            .and_then(|b| b.get("senderEmail"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        if sender.is_empty() {
            return json!({ "error": "Indique l'adresse d'expéditeur Brevo dans les réglages." });
        }
        let sender_name = d
            .get("brevo")
            .and_then(|b| b.get("senderName"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let text = args
            .get("text")
            .or_else(|| args.get("message"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let html = format!(
            "<div style=\"font-family:sans-serif;line-height:1.5\">{}</div>",
            text_to_html(text)
        );
        let subject: String = args
            .get("subject")
            .and_then(Value::as_str)
            .unwrap_or("Message")
            .chars()
            .take(200)
            .collect();
        let mut sender_obj = json!({ "email": sender });
        if !sender_name.is_empty() {
            sender_obj["name"] = json!(sender_name);
        }
        let body = json!({
            "sender": sender_obj,
            "to": [{ "email": to }],
            "subject": subject,
            "htmlContent": html,
            "textContent": text,
        });
        let res = client
            .post("https://api.brevo.com/v3/smtp/email")
            .header("api-key", &key)
            .header("accept", "application/json")
            .json(&body)
            .send()
            .await;
        let Ok(res) = res else {
            return json!({ "error": "Impossible de joindre l'outil (vérifie ta connexion)." });
        };
        let status = res.status();
        let j: Value = res.json().await.unwrap_or_else(|_| json!({}));
        if !status.is_success() {
            let m = j.get("message").cloned().unwrap_or(json!(status.as_u16()));
            return json!({ "error": format!("Brevo refuse l'envoi : {}", m.as_str().map(str::to_owned).unwrap_or_else(|| m.to_string())) });
        }
        return json!({ "ok": true, "message": format!("E-mail envoyé à {to}.") });
    }
    if kind == "brevo-contact" {
        let email = args
            .get("email")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned();
        if !email_ok(&email) {
            return json!({ "error": "Adresse e-mail du contact invalide." });
        }
        let mut body = json!({ "email": email, "updateEnabled": true, "attributes": {} });
        if let Some(f) = args.get("firstName").and_then(Value::as_str) {
            body["attributes"]["FIRSTNAME"] = json!(f);
        }
        if let Some(l) = args.get("lastName").and_then(Value::as_str) {
            body["attributes"]["LASTNAME"] = json!(l);
        }
        if let Some(l) = args.get("listId").and_then(Value::as_str) {
            if l.chars().all(|c| c.is_ascii_digit()) {
                if let Ok(n) = l.parse::<u64>() {
                    body["listIds"] = json!([n]);
                }
            }
        }
        let post = |b: Value| {
            client
                .post("https://api.brevo.com/v3/contacts")
                .header("api-key", key.clone())
                .header("accept", "application/json")
                .json(&b)
                .send()
        };
        let Ok(res) = post(body.clone()).await else {
            return json!({ "error": "Impossible de joindre l'outil (vérifie ta connexion)." });
        };
        let mut ok = res.status().is_success();
        let status = res.status().as_u16();
        let mut j: Value = res.json().await.unwrap_or_else(|_| json!({}));
        // French Brevo accounts name these attributes PRENOM and NOM.
        if !ok
            && j.get("message")
                .and_then(Value::as_str)
                .map(|m| m.to_lowercase().contains("attribute"))
                .unwrap_or(false)
            && body["attributes"]
                .as_object()
                .map(|o| !o.is_empty())
                .unwrap_or(false)
        {
            let mut attrs = Map::new();
            if let Some(f) = args.get("firstName").and_then(Value::as_str) {
                attrs.insert("PRENOM".into(), json!(f));
            }
            if let Some(l) = args.get("lastName").and_then(Value::as_str) {
                attrs.insert("NOM".into(), json!(l));
            }
            body["attributes"] = Value::Object(attrs);
            if let Ok(r) = post(body.clone()).await {
                ok = r.status().is_success();
                j = r.json().await.unwrap_or_else(|_| json!({}));
            }
        }
        if !ok {
            let m = j.get("message").cloned().unwrap_or(json!(status));
            return json!({ "error": format!("Brevo refuse le contact : {}", m.as_str().map(str::to_owned).unwrap_or_else(|| m.to_string())) });
        }
        return json!({ "ok": true, "message": format!("Contact {email} ajouté dans Brevo.") });
    }
    json!({ "error": "Type d'outil inconnu." })
}

/// The HTML body of a Brevo e-mail.
pub fn text_to_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\n', "<br>")
}

/// The user's tools offered to the model, then the local and MCP sections.
pub fn prompt_section(data_dir: &Path, results: bool) -> String {
    user_tools_section(data_dir)
        + &crate::local_tools::prompt_section(data_dir)
        + &crate::studios::prompt_section(data_dir)
        + &crate::mcp::prompt_section(data_dir, results)
}

/// Pulls the `[[OUTIL: …]]` tags out of an answer: the proposals to confirm, and the clean text.
pub fn extract(data_dir: &Path, raw: &str) -> Value {
    let tools = usable(data_dir);
    let mut proposals: Vec<Value> = Vec::new();
    let after_mcp = crate::mcp::has_results();
    let source = if after_mcp {
        crate::mcp::results_source()
    } else {
        String::new()
    };
    let re = Regex::new(r"(?i)\[\[\s*OUTIL\s*:\s*([a-z0-9-]+)\s*\|?\s*([\s\S]*?)\]\]").unwrap();
    let flag = |p: &mut serde_json::Map<String, Value>| {
        if after_mcp {
            p.insert("untrusted".into(), json!(true));
            p.insert("source".into(), json!(source));
        }
    };
    let text = re
        .replace_all(raw, |c: &regex::Captures| {
            let id = c.get(1).map(|m| m.as_str()).unwrap_or("").to_lowercase();
            let json_raw = c.get(2).map(|m| m.as_str()).unwrap_or("");
            let t = tools
                .iter()
                .find(|t| t.get("id").and_then(Value::as_str) == Some(id.as_str()));
            let is_local = t.is_none() && crate::local_tools::is_local(&id);
            let m = if t.is_none() && !is_local {
                crate::mcp::find(data_dir, &id)
            } else {
                None
            };
            if t.is_none() && !is_local && m.is_none() {
                return String::new();
            }
            let parsed = serde_json::from_str::<Value>(json_raw.trim())
                .or_else(|_| {
                    serde_json::from_str::<Value>(&json_raw.trim().replace(['“', '”'], "\""))
                })
                .unwrap_or_else(|_| json!({ "texte": json_raw.trim() }));
            let parsed = if parsed.is_object() {
                parsed
            } else {
                json!({ "valeur": parsed })
            };
            let mut clean = serde_json::Map::new();
            if let Some(o) = parsed.as_object() {
                for (k, v) in o.iter().take(20) {
                    let key: String = k.chars().take(40).collect();
                    let value = match v {
                        Value::String(s) => json!(s.chars().take(5000).collect::<String>()),
                        other => other.clone(),
                    };
                    clean.insert(key, value);
                }
            }
            let mut proposal = serde_json::Map::new();
            proposal.insert("tool".into(), json!(id));
            if is_local {
                proposal.insert("local".into(), json!(true));
                proposal.insert("args".into(), Value::Object(clean));
            } else if let Some((server, tool)) = m {
                if crate::mcp::first_yes(&server, &tool) {
                    proposal.insert("remember".into(), json!(true));
                }
                let label = format!(
                    "{} · {}",
                    server.get("name").and_then(Value::as_str).unwrap_or(""),
                    tool.get("title")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| tool.get("name").and_then(Value::as_str).unwrap_or(""))
                );
                proposal.insert("name".into(), json!(label));
                proposal.insert("kind".into(), json!("mcp"));
                proposal.insert("args".into(), Value::Object(clean));
            } else if let Some(t) = t {
                proposal.insert("tool".into(), t.get("id").cloned().unwrap_or(json!(id)));
                proposal.insert("name".into(), t.get("name").cloned().unwrap_or(json!("")));
                proposal.insert("kind".into(), t.get("kind").cloned().unwrap_or(json!("")));
                proposal.insert("args".into(), Value::Object(clean));
            }
            flag(&mut proposal);
            proposals.push(Value::Object(proposal));
            String::new()
        })
        .trim()
        .to_owned();
    json!({
        "text": text,
        "proposals": proposals,
        "mcpSource": if after_mcp { if source.is_empty() { "MCP".to_owned() } else { source } } else { String::new() },
    })
}

fn user_tools_section(data_dir: &Path) -> String {
    let tools = usable(data_dir);
    let partial: Vec<String> = connectors::list(data_dir)
        .iter()
        .filter(|c| {
            c.get("type").and_then(Value::as_str) == Some("notion")
                && c.get("hasToken").and_then(Value::as_bool).unwrap_or(false)
                && c.get("mcp")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .is_empty()
        })
        .map(|c| {
            format!(
                "« {} »",
                c.get("name").and_then(Value::as_str).unwrap_or("")
            )
        })
        .collect();
    let mut limits = if partial.is_empty() {
        String::new()
    } else {
        format!(
            "\n\nNOTION PAR CLÉ ({}) : il ne sert qu'à ranger les réunions et créer des tâches. Tu ne peux ni chercher, ni lire, ni modifier ses pages.",
            partial.join(", ")
        )
    };
    if !tools.is_empty() {
        limits +=
            "\nCes outils envoient seulement : ils ne te donnent pas accès aux messages reçus.";
    }
    if tools.is_empty() {
        return limits;
    }
    let mut p = "\n\nOUTILS : tu peux PROPOSER une action avec les outils ci-dessous. Pour cela, ajoute tout à la fin de ta réponse
une balise [[OUTIL: identifiant | {\"champ\": \"valeur\"}]] (un objet JSON valide sur une ligne). L'utilisateur verra la proposition
et devra cliquer sur « Confirmer » : rien n'est fait avant. Dans ta réponse parlée, dis en une phrase ce que tu proposes et demande
de confirmer à l'écran ; ne dis jamais que c'est déjà fait. Ne lis pas la balise à voix haute. Propose un outil seulement si
l'utilisateur le demande ou si c'est clairement utile ; s'il manque une information indispensable (une adresse e-mail…), demande-la d'abord.
N'invente jamais d'adresse e-mail.\nOutils disponibles :"
        .to_owned();
    for t in &tools {
        let kind = t.get("kind").and_then(Value::as_str).unwrap_or("");
        let (_, label, fields, use_) = KINDS
            .iter()
            .find(|(k, ..)| *k == kind)
            .copied()
            .unwrap_or(("", "", "", ""));
        let _ = label;
        let mut about = t
            .get("description")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(use_)
            .to_owned();
        if !about.is_empty() && !about.ends_with(['.', '!', '?', '…']) {
            about.push('.');
        }
        p += &format!(
            "\n- {} — {}{}{}",
            t.get("id").and_then(Value::as_str).unwrap_or(""),
            t.get("name").and_then(Value::as_str).unwrap_or(""),
            if about.is_empty() {
                String::new()
            } else {
                format!(" : {about}")
            },
            if fields.is_empty() {
                String::new()
            } else {
                format!(" Champs : {fields}.")
            }
        );
    }
    p + &limits
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("nemos-tools-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn lists_the_connectors_as_tools() {
        let d = dir("list");
        std::fs::write(
            d.join("connectors.json"),
            r#"{"connectors":[
              {"id":"aaaaaa111111","type":"slack","name":"Équipe"},
              {"id":"bbbbbb222222","type":"webhook","name":"Hook","method":"GET"},
              {"id":"cccccc333333","type":"notion","name":"Notion","meetingsDb":"m","tasksDb":"t"},
              {"id":"dddddd444444","type":"email","name":"Boîte","host":"h","fromEmail":"a@b.fr"}
            ]}"#,
        )
        .unwrap();
        std::fs::write(
            d.join("MES_CLES.txt"),
            "CONNECTOR_AAAAAA111111_URL=https://hooks.slack.com/x\nCONNECTOR_CCCCCC333333_TOKEN=x\n",
        )
        .unwrap();
        let out = list(&d);
        let tools = out["tools"].as_array().unwrap();
        // slack and webhook have no secret: not ready. notion has a token + tasks, email is ready.
        let ids: Vec<&str> = tools
            .iter()
            .map(|t| t.get("id").and_then(Value::as_str).unwrap_or(""))
            .collect();
        assert!(ids.contains(&"service-notion"), "{ids:?}");
        assert!(ids.contains(&"service-boite"), "{ids:?}");
        assert!(!ids.contains(&"service-equipe-support"), "{ids:?}");
        assert_eq!(out["brevo"]["hasKey"], false);
    }

    #[test]
    fn brevo_key_and_sender_are_validated() {
        let d = dir("brevo");
        let err = set_brevo(&d, &json!({ "key": "nope" })).unwrap_err();
        assert!(err.starts_with("Une clé API Brevo"));
        set_brevo(
            &d,
            &json!({ "key": "xkeysib-abcdefghij0123456789", "senderEmail": "a@b.fr", "senderName": "Moi" }), // ci-secret-ignore: a fake key for the test
        )
        .unwrap();
        let out = list(&d);
        assert_eq!(out["brevo"]["hasKey"], true);
        assert_eq!(out["brevo"]["senderEmail"], "a@b.fr");
        assert_eq!(out["brevo"]["senderName"], "Moi");
        // both Brevo tools are offered now
        let ids: Vec<String> = out["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["id"].as_str().unwrap_or("").to_owned())
            .collect();
        assert!(ids.contains(&"brevo-email".to_owned()));
        assert!(ids.contains(&"brevo-contact".to_owned()));
        assert!(set_brevo(&d, &json!({ "senderEmail": "pas-un-email" })).is_err());
        remove_brevo(&d);
        assert_eq!(list(&d)["brevo"]["hasKey"], false);
        assert!(list(&d)["tools"].as_array().unwrap().is_empty());
    }

    #[test]
    fn migrates_a_legacy_webhook_tool() {
        let d = dir("migrate");
        std::fs::write(
            d.join("outils.json"),
            r#"{"tools":[{"id":"mon-hook","kind":"webhook","name":"Hook","method":"GET"}],"brevo":{}}"#,
        )
        .unwrap();
        std::fs::write(
            d.join("MES_CLES.txt"),
            "OUTIL_MON_HOOK_URL=https://example.test/h\n",
        )
        .unwrap();
        migrate(&d);
        assert_eq!(connectors::list(&d).len(), 1);
        assert_eq!(connectors::list(&d)[0]["type"], "webhook");
        assert!(read(&d)["tools"].as_array().unwrap().is_empty());
        assert!(!read_keys(&d).contains_key("OUTIL_MON_HOOK_URL"));
    }

    #[test]
    fn slugs_like_node() {
        assert_eq!(slug("Équipe Support"), "equipe-support");
        assert_eq!(slug("  "), "service");
        assert_eq!(slug("!!!"), "service");
        assert_eq!(slug("Notion (pro)"), "notion-pro");
    }
}
