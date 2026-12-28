// The names the user gives to the speakers of a meeting: `speakerNames` in reunion.json, { label: name }.
// The segments keep their label, so a name can be taken back; what leaves the note reads the names.

use std::path::Path;

use serde_json::{json, Map, Value};

use crate::js::string;
use crate::meetings;

const MAX_NAMES: usize = 50;
const MAX_LEN: usize = 80;

/// The meeting as it should be read: each segment's speaker replaced by the name chosen for its label.
pub fn named(m: &Value) -> Value {
    let names = match m.get("speakerNames").and_then(Value::as_object) {
        Some(n) if !n.is_empty() => n,
        _ => return m.clone(),
    };
    let mut out = m.clone();
    if let Some(list) = out.get_mut("transcript").and_then(Value::as_array_mut) {
        for s in list {
            let name = string(names.get(&string(s.get("speaker"))));
            if !name.is_empty() {
                s["speaker"] = json!(name);
            }
        }
    }
    out
}

/// Kept names only: strings, trimmed, short; an empty name gives the label back.
fn clean(names: &Value) -> Map<String, Value> {
    let cut = |s: &str| s.trim().chars().take(MAX_LEN).collect::<String>();
    names
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| {
            let (label, name) = (cut(k), cut(v.as_str()?));
            (!label.is_empty() && !name.is_empty() && name != label).then(|| (label, json!(name)))
        })
        .take(MAX_NAMES)
        .collect()
}

/// Merges `{ speakerNames: { label: name } }` into the note; an empty name removes that label's name.
pub fn rename(data_dir: &Path, id: &str, b: &Value) -> Value {
    let _editing = meetings::editing();
    let Some(mut m) = meetings::read(data_dir, id) else {
        return json!({ "error": "Note introuvable." });
    };
    let Some(patch) = b.get("speakerNames").and_then(Value::as_object) else {
        return json!({ "error": "Aucun nom à enregistrer." });
    };
    let mut names = m
        .get("speakerNames")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    for k in patch.keys() {
        names.remove(k.trim());
    }
    names.extend(clean(&Value::Object(patch.clone())));
    let names = clean(&Value::Object(names));
    if names.is_empty() {
        if let Some(o) = m.as_object_mut() {
            o.remove("speakerNames");
        }
    } else {
        m["speakerNames"] = Value::Object(names.clone());
    }
    meetings::write(data_dir, &m);
    json!({ "ok": true, "speakerNames": names })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(dir: &Path) -> Value {
        let m = json!({
            "id": "2026-12-22-1000-abcd",
            "title": "Point",
            "transcript": [
                { "speaker": "Moi", "text": "Bonjour" },
                { "speaker": "Les autres", "text": "Salut" }
            ]
        });
        meetings::write(dir, &m);
        m
    }

    #[test]
    fn reads_the_chosen_names_without_touching_the_labels() {
        let m = json!({
            "speakerNames": { "Les autres": "Claire" },
            "transcript": [{ "speaker": "Moi", "text": "a" }, { "speaker": "Les autres", "text": "b" }]
        });
        let n = named(&m);
        assert_eq!(n["transcript"][0]["speaker"], "Moi");
        assert_eq!(n["transcript"][1]["speaker"], "Claire");
        assert_eq!(m["transcript"][1]["speaker"], "Les autres");
        let plain = json!({ "transcript": [{ "speaker": "Moi" }] });
        assert_eq!(named(&plain), plain);
    }

    #[test]
    fn a_name_waits_for_the_other_edits() {
        let dir = tempfile::tempdir().unwrap();
        let id = string(note(dir.path()).get("id"));
        let m = meetings::tests::waits_its_turn(dir.path(), &id, || {
            rename(
                dir.path(),
                &id,
                &json!({ "speakerNames": { "Moi": "Claire" } }),
            );
        });
        assert_eq!(m.unwrap()["speakerNames"]["Moi"], "Claire");
    }

    #[test]
    fn keeps_the_names_and_gives_a_label_back() {
        let dir = tempfile::tempdir().unwrap();
        let m = note(dir.path());
        let id = string(m.get("id"));
        let r = rename(
            dir.path(),
            &id,
            &json!({ "speakerNames": { "Les autres": "  Claire  ", "Moi": "Alexis" } }),
        );
        assert_eq!(
            r["speakerNames"],
            json!({ "Les autres": "Claire", "Moi": "Alexis" })
        );
        let saved = meetings::read(dir.path(), &id).unwrap();
        assert_eq!(saved["speakerNames"]["Les autres"], "Claire");
        assert_eq!(saved["transcript"][1]["speaker"], "Les autres");

        rename(dir.path(), &id, &json!({ "speakerNames": { "Moi": "" } }));
        let saved = meetings::read(dir.path(), &id).unwrap();
        assert_eq!(saved["speakerNames"], json!({ "Les autres": "Claire" }));
        rename(
            dir.path(),
            &id,
            &json!({ "speakerNames": { "Les autres": "Les autres" } }),
        );
        let saved = meetings::read(dir.path(), &id).unwrap();
        assert!(saved.get("speakerNames").is_none());
    }

    #[test]
    fn refuses_what_is_not_a_list_of_names() {
        let dir = tempfile::tempdir().unwrap();
        let id = string(note(dir.path()).get("id"));
        assert!(rename(dir.path(), &id, &json!({})).get("error").is_some());
        assert!(rename(dir.path(), "nope", &json!({ "speakerNames": {} }))
            .get("error")
            .is_some());
        let r = rename(
            dir.path(),
            &id,
            &json!({ "speakerNames": { "Les autres": 3, "B": "x".repeat(200) } }),
        );
        assert_eq!(r["speakerNames"]["B"].as_str().unwrap().chars().count(), 80);
        assert!(r["speakerNames"].get("Les autres").is_none());
    }
}
