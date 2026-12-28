// The plan a Dialogue conversation follows, and the "desk" of one turn: what the model writes there
// (documents, a plan, ticked steps) is taken out of its answer here, so dialogue.rs only calls it.
// The plan is in `sessions/<id>.docs/plan.json`: it is backed up and deleted with the conversation.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use serde_json::{json, Value};

use crate::documents;
use crate::js::string;
use crate::regex_once::optional_regex;

const MAX_STEPS: usize = 30;

const PLAN_MODE: &str = "MODE PLAN : ne fais RIEN pour l'instant (aucune action, aucun outil qui agit, aucun fichier, aucune délégation). Réfléchis et propose un plan : une courte phrase, puis les étapes entre deux balises, chacune sur sa ligne :
[[PLAN: titre court]]
- première étape
- deuxième étape
[[FIN_PLAN]]
Des étapes concrètes et vérifiables, dix au plus. Pose une question s'il te manque quelque chose d'important. L'utilisateur corrige le plan puis clique « Passer à l'action ».";

const FOLLOW: &str = "PLAN : un plan suivi est affiché à l'utilisateur, avec des cases. Quand une étape est réellement faite (pas seulement proposée ou en attente de confirmation), coche-la avec [[ETAPE_FAITE: numéro]] à la fin de ta réponse (plusieurs : [[ETAPE_FAITE: 1, 2]]). N'annonce pas les balises.";

pub fn read(data_dir: &Path, session: &str) -> Option<Value> {
    let file = documents::folder(data_dir, session)?.join("plan.json");
    serde_json::from_str::<Value>(&fs::read_to_string(file).ok()?)
        .ok()
        .filter(|p| p["steps"].as_array().is_some_and(|s| !s.is_empty()))
}

fn line(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(300)
        .collect()
}

fn store(
    data_dir: &Path,
    session: &str,
    title: &str,
    steps: Vec<Value>,
    untrusted: bool,
) -> Option<Value> {
    let dir = documents::folder(data_dir, session)?;
    if steps.is_empty() {
        let _ = fs::remove_file(dir.join("plan.json"));
        return None;
    }
    let plan = json!({ "title": line(title), "steps": steps, "untrusted": untrusted });
    fs::create_dir_all(&dir).ok()?;
    fs::write(
        dir.join("plan.json"),
        serde_json::to_string_pretty(&plan).ok()?,
    )
    .ok()?;
    Some(plan)
}

fn steps_of(v: &Value) -> Vec<Value> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|s| json!({ "text": line(&string(s.get("text"))), "done": s.get("done") == Some(&json!(true)) }))
        .filter(|s| !string(s.get("text")).is_empty())
        .take(MAX_STEPS)
        .collect()
}

/// The plan as the user edited it; no step left drops it. Steps they did not write keep its distrust.
pub fn save_user(data_dir: &Path, session: &str, plan: &Value) -> Option<Value> {
    let old = read(data_dir, session);
    let steps = steps_of(&plan["steps"]);
    let untrusted = old.as_ref().is_some_and(|o| {
        o["untrusted"] == json!(true)
            && steps_of(&o["steps"])
                .iter()
                .any(|a| steps.iter().any(|b| a["text"] == b["text"]))
    });
    store(
        data_dir,
        session,
        &string(plan.get("title")),
        steps,
        untrusted,
    )
}

/// A new plan from the model; a step it kept stays ticked.
fn replace(data_dir: &Path, session: &str, title: &str, steps: &[String], untrusted: bool) {
    let old = read(data_dir, session)
        .map(|o| steps_of(&o["steps"]))
        .unwrap_or_default();
    let steps = steps
        .iter()
        .take(MAX_STEPS)
        .map(|t| {
            let t = line(t);
            let done = old
                .iter()
                .any(|s| s["text"] == json!(t) && s["done"] == json!(true));
            json!({ "text": t, "done": done })
        })
        .collect();
    store(data_dir, session, title, steps, untrusted);
}

fn tick(data_dir: &Path, session: &str, numbers: &[usize]) {
    let Some(mut plan) = read(data_dir, session) else {
        return;
    };
    for n in numbers {
        if let Some(s) = n.checked_sub(1).and_then(|i| plan["steps"].get_mut(i)) {
            s["done"] = json!(true);
        }
    }
    let steps = steps_of(&plan["steps"]);
    let untrusted = plan["untrusted"] == json!(true);
    store(
        data_dir,
        session,
        &string(plan.get("title")),
        steps,
        untrusted,
    );
}

/// What an answer says about the plan.
#[derive(Default, Debug, PartialEq)]
pub struct Tags {
    /// Title and steps of a new plan.
    pub plan: Option<(String, Vec<String>)>,
    /// Numbers of the steps done, from 1.
    pub done: Vec<usize>,
}

/// Takes the plan tags out of an answer; the steps of a new plan stay in it as a list.
pub fn take(raw: &str) -> (String, Tags) {
    let mut tags = Tags::default();
    let (Some(block), Some(done), Some(mark)) = (
        optional_regex(
            r"(?is)\[\[\s*PLAN\s*(?::\s*([^\]\n]*?))?\s*\]\](.*?)(?:\[\[\s*FIN[_ ]PLAN\s*\]\]|\z)",
        ),
        optional_regex(r"(?i)\[\[\s*[EÉé]TAPE[_ ]FAITE\s*:\s*([^\]\n]*?)\s*\]\]"),
        optional_regex(r"^\s*(?:[-*+•]|\d{1,2}[.)])\s+(?:\[[ xX]?\]\s*)?"),
    ) else {
        return (raw.to_owned(), tags);
    };
    let text = block.replace_all(raw, |c: &regex::Captures| {
        let steps: Vec<String> = c[2]
            .lines()
            .filter(|l| mark.is_match(l))
            .map(|l| mark.replace(l, "").trim().to_owned())
            .filter(|l| !l.is_empty())
            .take(MAX_STEPS)
            .collect();
        if steps.is_empty() {
            return String::new();
        }
        let shown = steps
            .iter()
            .enumerate()
            .map(|(i, s)| format!("{}. {s}", i + 1))
            .collect::<Vec<_>>()
            .join("\n");
        let title = c.get(1).map_or("", |m| m.as_str()).to_owned();
        tags.plan = Some((title, steps));
        format!("\n{shown}\n")
    });
    let text = done.replace_all(&text, |c: &regex::Captures| {
        tags.done.extend(
            c[1].split(|x: char| !x.is_ascii_digit())
                .filter_map(|n| n.parse::<usize>().ok()),
        );
        String::new()
    });
    (text.trim().to_owned(), tags)
}

fn plan_context(plan: &Value) -> String {
    let steps: String = steps_of(&plan["steps"])
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let tick = if s["done"] == json!(true) { "x" } else { " " };
            format!("\n{}. [{tick}] {}", i + 1, string(s.get("text")))
        })
        .collect();
    let all = format!("{}{steps}", string(plan.get("title")))
        .replace("<<<", "« ")
        .replace(">>>", " »")
        .replace("[[", "[ [");
    format!("\n\nPLAN SUIVI :\n<<<PLAN>>>\n{all}\n<<<FIN_PLAN>>>")
}

/// The documents and the plan during one turn of the Dialogue.
pub struct Desk<'a> {
    data_dir: &'a Path,
    session: String,
    on: bool,
    planning: bool,
    wanted: Vec<String>,
    seen: HashSet<String>,
    written: Vec<String>,
    errors: Vec<String>,
}

impl<'a> Desk<'a> {
    /// `on`: the Dialogue itself (not an agent on a task, not the Assistant), with a conversation.
    pub fn new(data_dir: &'a Path, session: &str, on: bool, planning: bool) -> Self {
        Self {
            data_dir,
            session: session.to_owned(),
            on: on && documents::folder(data_dir, session).is_some(),
            planning,
            wanted: Vec::new(),
            seen: HashSet::new(),
            written: Vec::new(),
            errors: Vec::new(),
        }
    }

    /// Added to the orders.
    pub fn orders(&self) -> String {
        let mut out = String::new();
        if self.planning {
            out += &format!("\n\n{PLAN_MODE}");
        }
        if self.on && !self.planning {
            let documents = documents::prompt(self.data_dir);
            if !documents.is_empty() {
                out += &documents;
                out += &crate::design::orders(self.data_dir);
            }
            out += &crate::images::orders(self.data_dir);
        }
        out
    }

    /// What goes with the question. -> (context, the plan was written from outside data).
    pub fn context(&self) -> (String, bool) {
        if !self.on {
            return (String::new(), false);
        }
        let mut out = documents::context(self.data_dir, &self.session);
        let mut untrusted = false;
        if let Some(plan) = read(self.data_dir, &self.session) {
            out += &plan_context(&plan);
            if !self.planning {
                out += &format!("\n{FOLLOW}");
                untrusted = plan["untrusted"] == json!(true);
            }
        }
        (out, untrusted)
    }

    /// Takes everything of its own out of a raw answer and does it.
    pub fn take(&mut self, raw: &str, untrusted: bool) -> String {
        let (text, docs) = documents::take(raw);
        let (text, reads) = documents::take_reads(&text);
        let (mut text, tags) = take(&text);
        if !self.on {
            return text;
        }
        if !self.planning {
            for d in docs {
                if d.cut {
                    self.errors.push(format!(
                        "« {} » est incomplet : la réponse a été coupée.",
                        d.name.chars().take(80).collect::<String>()
                    ));
                    continue;
                }
                // its studio is off: the card that turns it on, instead of the file
                if let Some(id) = documents::off_studio(self.data_dir, &d.name) {
                    let tag = format!("[[OUTIL: {} | {{\"id\": \"{id}\"}}]]", crate::studios::TOOL);
                    if !text.contains(&tag) {
                        text = format!("{text}\n{tag}").trim().to_owned();
                    }
                    continue;
                }
                match documents::write(self.data_dir, &self.session, &d.name, &d.content, untrusted)
                {
                    Ok(name) => {
                        self.written.retain(|x| *x != name);
                        self.written.push(name);
                    }
                    Err(e) => self.errors.push(e),
                }
            }
            if !tags.done.is_empty() {
                tick(self.data_dir, &self.session, &tags.done);
            }
        }
        if let Some((title, steps)) = tags.plan {
            replace(self.data_dir, &self.session, &title, &steps, untrusted);
        }
        self.wanted = reads
            .into_iter()
            .filter(|n| self.seen.insert(n.to_lowercase()))
            .take(3)
            .collect();
        text
    }

    /// The model asked to read a document it has not read yet in this turn.
    pub fn wants_read(&self) -> bool {
        !self.wanted.is_empty()
    }

    /// -> (context, one of them holds outside data, what was read).
    pub fn read(&mut self) -> (String, bool, Vec<String>) {
        let (mut out, mut untrusted, mut labels) = (String::new(), false, Vec::new());
        for name in std::mem::take(&mut self.wanted) {
            let (text, outside) = documents::read_context(self.data_dir, &self.session, &name);
            out += &text;
            untrusted |= outside;
            labels.push(format!(
                "document « {} »",
                name.chars().take(80).collect::<String>()
            ));
        }
        (out, untrusted, labels)
    }

    /// The turn may make files: not in plan mode, nor for an agent on a task or a phone.
    pub fn makes_files(&self) -> bool {
        self.on && !self.planning
    }

    /// A picture made in the turn (images.rs), or why there is none.
    pub fn add_image(&mut self, made: Result<String, String>) {
        match made {
            Ok(name) => self.written.push(name),
            Err(e) => self.errors.push(e),
        }
    }

    /// The answer when the model only wrote files.
    pub fn done_text(&self) -> Option<String> {
        if !self.written.is_empty() {
            return Some(format!("C'est prêt : {}.", self.written.join(", ")));
        }
        self.errors.first().cloned()
    }

    pub fn finish(&self, out: &mut Value) {
        if !self.on {
            return;
        }
        if !self.written.is_empty() {
            out["documents"] = json!(self.written);
        }
        if !self.errors.is_empty() {
            out["documentErrors"] = json!(self.errors);
        }
        // the page draws the plan again, ticked or new
        out["plan"] = read(self.data_dir, &self.session).unwrap_or(Value::Null);
        if self.planning {
            out["planning"] = json!(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: &str = "2026-01-01-101010-abcd";

    #[test]
    fn reads_the_plan_tags() {
        let (text, tags) = take("Voici.\n[[PLAN: Fête]]\n- Lieu\n2) Invités\nblabla\n[[FIN_PLAN]]\n[[ETAPE_FAITE: 1, 2]]");
        assert_eq!(text, "Voici.\n\n1. Lieu\n2. Invités");
        assert_eq!(
            tags.plan,
            Some((
                "Fête".to_owned(),
                vec!["Lieu".to_owned(), "Invités".to_owned()]
            ))
        );
        assert_eq!(tags.done, [1, 2]);
        assert_eq!(take("rien"), ("rien".to_owned(), Tags::default()));
    }

    #[test]
    fn a_plan_is_followed_and_edited() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        replace(d, S, "T", &["a".to_owned(), "b".to_owned()], true);
        tick(d, S, &[2, 9, 0]);
        replace(d, S, "T", &["b".to_owned(), "c".to_owned()], true);
        let plan = read(d, S).unwrap();
        assert_eq!(plan["steps"][0]["done"], true);
        assert_eq!(plan["steps"][1]["done"], false);
        // every step rewritten by the user: the plan is theirs
        let mine = save_user(
            d,
            S,
            &json!({ "title": "T", "steps": [{ "text": "à moi" }] }),
        )
        .unwrap();
        assert_eq!(mine["untrusted"], false);
        assert!(save_user(d, S, &json!({ "steps": [] })).is_none());
        assert!(read(d, S).is_none());
    }

    #[test]
    fn a_studio_that_is_off_makes_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        crate::studios::set(d, "presentations", false).unwrap();
        let mut desk = Desk::new(d, S, true, false);
        let orders = desk.orders();
        assert!(!orders.contains(".pptx") && orders.contains(".xlsx"));
        let text = desk.take(
            "[[DOCUMENT: a.pptx]]\n# A\n[[FIN_DOCUMENT]]\n[[DOCUMENT: b.md]]\n# B\n[[FIN_DOCUMENT]]",
            false,
        );
        assert_eq!(text, r#"[[OUTIL: studio | {"id": "presentations"}]]"#);
        assert_eq!(desk.written, ["b.md"]);
        // a file made before stays readable
        crate::studios::set(d, "documents", false).unwrap();
        assert!(documents::read(d, S, "b.md").is_some());
        assert!(documents::write(d, S, "b.md", "x", false).is_err());
        for id in ["maquettes", "tableurs"] {
            crate::studios::set(d, id, false).unwrap();
        }
        // only the pictures are left (images.rs)
        assert_eq!(desk.orders(), crate::images::orders(d));
    }

    #[test]
    fn plan_mode_writes_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let mut desk = Desk::new(dir.path(), S, true, true);
        desk.take(
            "[[DOCUMENT: a.md]]\nx\n[[FIN_DOCUMENT]]\n[[PLAN: P]]\n- x\n[[FIN_PLAN]]",
            false,
        );
        assert_eq!(documents::list(dir.path(), S)["docs"], json!([]));
        assert!(read(dir.path(), S).is_some());
        assert!(desk.done_text().is_none());
    }
}
