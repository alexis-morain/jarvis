// Clarifying questions (#302): instead of guessing, the model may ask ONE question with a few answers
// to click, [[QUESTION: la question | choix 1 | choix 2 | choix 3]]. Port of clarify.js.

use regex::Regex;
use serde_json::{json, Value};

pub const OPTIONS_MAX: usize = 4;
const QUESTION_MAX: usize = 300;
const OPTION_MAX: usize = 80;

pub const PROMPT: &str = "\n\nQUESTION DE CLARIFICATION (seulement quand l'utilisateur est devant l'écran) : si la demande est ambiguë ou qu'il te manque une information, et qu'une mauvaise supposition
gâcherait ta réponse (destinataire, ton, longueur, cible, choix entre plusieurs pistes…), ne devine pas : pose UNE question courte et
mets à la fin de ta réponse [[QUESTION: ta question | réponse possible 1 | réponse possible 2 | réponse possible 3]] (2 à 4 réponses
courtes, la plus probable en premier ; l'utilisateur peut aussi écrire autre chose). Écris aussi la question dans ta réponse, en une phrase.
Une seule question à la fois, et seulement quand c'est vraiment utile : si tu peux répondre avec une hypothèse raisonnable, réponds et dis-la.";

fn tag_re() -> &'static Regex {
    crate::regex_once::optional_regex(r"(?i)\[\[\s*QUESTION\s*:\s*([\s\S]*?)\]\]").unwrap()
}

fn spaces_re() -> &'static Regex {
    crate::regex_once::optional_regex(r"\s+").unwrap()
}

fn blanks_re() -> &'static Regex {
    crate::regex_once::optional_regex(r"\n{3,}").unwrap()
}

fn one_line(s: &str, max: usize) -> String {
    spaces_re()
        .replace_all(s, " ")
        .trim()
        .chars()
        .take(max)
        .collect()
}

/// `{ text, ask }`: text keeps what the model wrote (or the question when it wrote only the tag),
/// ask is `{ question, options }` or null.
pub fn parse(raw: &str) -> Value {
    let s = raw.to_owned();
    let Some(caps) = tag_re().captures(&s) else {
        return json!({ "text": s, "ask": Value::Null });
    };
    let inner = caps.get(1).map(|m| m.as_str()).unwrap_or("").to_owned();
    let mut parts: Vec<String> = inner
        .split('|')
        .map(|p| one_line(p, OPTION_MAX * 4))
        .collect();
    let question = if parts.is_empty() {
        String::new()
    } else {
        one_line(&parts.remove(0), QUESTION_MAX)
    };
    let mut seen: Vec<String> = Vec::new();
    let mut options: Vec<Value> = Vec::new();
    for p in parts {
        let p = one_line(&p, OPTION_MAX);
        if p.is_empty() {
            continue;
        }
        let low = p.to_lowercase();
        if seen.contains(&low) {
            continue;
        }
        seen.push(low);
        options.push(json!(p));
    }
    options.truncate(OPTIONS_MAX);
    // only the first tag is removed, like String.replace with a non-global regex
    let text = blanks_re()
        .replace_all(tag_re().replace(&s, "").trim(), "\n\n")
        .trim()
        .to_owned();
    if question.is_empty() {
        return json!({ "text": text, "ask": Value::Null });
    }
    let text = if text.is_empty() {
        question.clone()
    } else {
        text
    };
    json!({ "text": text, "ask": { "question": question, "options": options } })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_plain_answer() {
        let r = parse("Voici ma réponse.");
        assert_eq!(r["text"], "Voici ma réponse.");
        assert!(r["ask"].is_null());
    }

    #[test]
    fn reads_a_question_and_its_answers() {
        let r = parse("Je peux t'aider.\n\n[[QUESTION: Pour qui ? | Alex | Léa | toute l'équipe]]");
        assert_eq!(r["ask"]["question"], "Pour qui ?");
        assert_eq!(
            r["ask"]["options"],
            json!(["Alex", "Léa", "toute l'équipe"])
        );
        assert_eq!(r["text"], "Je peux t'aider.");
    }

    #[test]
    fn drops_the_empty_and_the_repeated_answers() {
        let r =
            parse("[[QUESTION: Où ? | Ici | ici |  | Ailleurs | Encore | Trop | Trop2 | Trop3]]");
        assert_eq!(
            r["ask"]["options"],
            json!(["Ici", "Ailleurs", "Encore", "Trop"])
        );
    }

    #[test]
    fn falls_back_to_the_question_as_the_text() {
        let r = parse("[[QUESTION: Quelle langue ? | Français | Anglais]]");
        assert_eq!(r["text"], "Quelle langue ?");
        assert_eq!(r["ask"]["options"], json!(["Français", "Anglais"]));
        // a tag without a question is just removed
        let r = parse("Bonjour\n\n[[QUESTION:  | oui ]]");
        assert_eq!(r["text"], "Bonjour");
        assert!(r["ask"].is_null());
    }

    #[test]
    fn squeezes_the_blank_lines_around_a_question() {
        // without a tag the text comes back untouched
        let r = parse("Salut   toi\n\n\n\nça   va ?");
        assert_eq!(r["text"], "Salut   toi\n\n\n\nça   va ?");
        let r = parse("Salut\n\n\n\n[[QUESTION: Où ? | Ici | Là]]");
        assert_eq!(r["text"], "Salut");
    }
}
