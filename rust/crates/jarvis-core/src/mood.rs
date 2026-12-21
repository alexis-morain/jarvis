// The sphere's mood (#523): the AI picks one in its own answer with a [[HUMEUR: …]] tag, at no extra
// call. The tag is stripped before anything else reads the text. Port of mood.js.

use regex::Regex;
use serde_json::{json, Value};

pub const MOODS: [&str; 5] = ["calm", "happy", "curious", "sorry", "alert"];

pub const WORDS: [(&str, &[&str]); 5] = [
    (
        "calm",
        &[
            "calm",
            "calme",
            "calmee",
            "serein",
            "sereine",
            "pose",
            "posee",
            "tranquille",
            "zen",
            "apaise",
            "apaisee",
            "relaxed",
            "peaceful",
            "serene",
            "ruhig",
            "gelassen",
            "tranquilo",
            "tranquila",
            "calmo",
            "calma",
            "sereno",
            "serena",
            "tranquillo",
            "спокойно",
            "спокойный",
            "平静",
            "落ち着いた",
            "शांत",
            "শান্ত",
            "هادئ",
        ],
    ),
    (
        "happy",
        &[
            "happy",
            "content",
            "contente",
            "heureux",
            "heureuse",
            "joyeux",
            "joyeuse",
            "ravi",
            "ravie",
            "joy",
            "glad",
            "cheerful",
            "pleased",
            "delighted",
            "froh",
            "frohlich",
            "glucklich",
            "feliz",
            "alegre",
            "contente",
            "felice",
            "счастлив",
            "счастлива",
            "радостно",
            "рад",
            "开心",
            "高兴",
            "快乐",
            "嬉しい",
            "楽しい",
            "खुश",
            "খুশি",
            "سعيد",
            "سعيدة",
        ],
    ),
    (
        "curious",
        &[
            "curious",
            "curieux",
            "curieuse",
            "interesse",
            "interessee",
            "intrigue",
            "intriguee",
            "interested",
            "intrigued",
            "inquisitive",
            "neugierig",
            "interessiert",
            "curioso",
            "curiosa",
            "интересно",
            "любопытно",
            "любопытный",
            "好奇",
            "好奇的",
            "興味深い",
            "気になる",
            "उत्सुक",
            "কৌতূহলী",
            "فضولي",
            "فضولية",
        ],
    ),
    (
        "sorry",
        &[
            "sorry",
            "sad",
            "apologetic",
            "regret",
            "desole",
            "desolee",
            "triste",
            "navre",
            "navree",
            "dole",
            "dolee",
            "leid",
            "traurig",
            "entschuldigung",
            "lo siento",
            "arrepentido",
            "apenado",
            "dispiaciuto",
            "mi dispiace",
            "извини",
            "извините",
            "жаль",
            "грустно",
            "печально",
            "抱歉",
            "对不起",
            "难过",
            "ごめんなさい",
            "申し訳ない",
            "悲しい",
            "माफ",
            "माफ़ी",
            "दुखी",
            "দুঃখিত",
            "أعتذر",
            "آسف",
            "حزين",
        ],
    ),
    (
        "alert",
        &[
            "alert",
            "alerte",
            "attention",
            "vigilant",
            "vigilante",
            "prudent",
            "prudente",
            "urgent",
            "urgence",
            "warning",
            "careful",
            "caution",
            "achtung",
            "warnung",
            "vorsicht",
            "alerta",
            "atencion",
            "cuidado",
            "attenzione",
            "allerta",
            "allarme",
            "внимание",
            "осторожно",
            "тревога",
            "注意",
            "警告",
            "警戒",
            "सावधान",
            "चेतावनी",
            "সতর্ক",
            "সতর্কতা",
            "تحذير",
            "انتبه",
            "احترس",
        ],
    ),
];

pub const PROMPT: &str = "\n\nHUMEUR DE LA SPHÈRE : à la toute fin de ta réponse, ajoute une seule balise [[HUMEUR: …]] avec l'une de ces cinq humeurs selon le ton de ta réponse : calme, content, curieux, désolé, alerte. Exemple : [[HUMEUR: content]]. Elle n'est jamais lue à voix haute ni montrée : ne l'explique pas et ne la mets pas dans une phrase.";

fn tag_re() -> &'static Regex {
    crate::regex_once::optional_regex(
        r"(?i)\[\[\s*(?:HUMEUR|MOOD)\s*[:=]\s*([^\]\n]{0,60}?)\s*\]\]",
    )
    .unwrap()
}

fn spaces() -> &'static Regex {
    crate::regex_once::optional_regex(r"\s+").unwrap()
}

/// The letter a diacritic is dropped from (Node's `normalize("NFD")` + remove U+0300–U+036F).
/// Only the Latin characters that really decompose; Œ, Ø, Æ, Ł, Đ… have no decomposition and stay.
pub fn base_letter(c: char) -> Option<char> {
    Some(match c {
        'À'..='Å' => 'A',
        'Ç' => 'C',
        'È'..='Ë' => 'E',
        'Ì'..='Ï' => 'I',
        'Ñ' => 'N',
        'Ò'..='Ö' => 'O',
        'Ù'..='Ü' => 'U',
        'Ý' => 'Y',
        'à'..='å' => 'a',
        'ç' => 'c',
        'è'..='ë' => 'e',
        'ì'..='ï' => 'i',
        'ñ' => 'n',
        'ò'..='ö' => 'o',
        'ù'..='ü' => 'u',
        'ý' | 'ÿ' => 'y',
        'Ā' | 'Ă' | 'Ą' => 'A',
        'Ć' | 'Ĉ' | 'Ċ' | 'Č' => 'C',
        'Ď' => 'D',
        'Ē' | 'Ĕ' | 'Ė' | 'Ę' | 'Ě' => 'E',
        'Ĝ' | 'Ğ' | 'Ġ' | 'Ģ' => 'G',
        'Ĥ' | 'Ħ' => 'H',
        'Ĩ' | 'Ī' | 'Ĭ' | 'Į' | 'İ' => 'I',
        'Ĵ' => 'J',
        'Ķ' => 'K',
        'Ĺ' | 'Ļ' | 'Ľ' => 'L',
        'Ń' | 'Ņ' | 'Ň' => 'N',
        'Ō' | 'Ŏ' | 'Ő' => 'O',
        'Ŕ' | 'Ŗ' | 'Ř' => 'R',
        'Ś' | 'Ŝ' | 'Ş' | 'Š' => 'S',
        'Ţ' | 'Ť' => 'T',
        'Ũ' | 'Ū' | 'Ŭ' | 'Ů' | 'Ű' | 'Ų' => 'U',
        'Ŵ' => 'W',
        'Ŷ' | 'Ÿ' => 'Y',
        'Ź' | 'Ż' | 'Ž' => 'Z',
        'ā' | 'ă' | 'ą' => 'a',
        'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' => 'd',
        'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ĥ' | 'ħ' => 'h',
        'ĩ' | 'ī' | 'ĭ' | 'į' => 'i',
        'ĵ' => 'j',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' => 'l',
        'ń' | 'ņ' | 'ň' => 'n',
        'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' => 's',
        'ţ' | 'ť' => 't',
        'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ŵ' => 'w',
        'ŷ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        _ => return None,
    })
}

fn clean(word: &str) -> String {
    let lower = word.to_lowercase();
    let mut stripped = String::with_capacity(lower.len());
    for c in lower.chars() {
        stripped.push(base_letter(c).unwrap_or(c));
    }
    let trimmed = stripped.trim_end_matches(['.', '!', '?', ',', ';', ':']);
    spaces().replace_all(trimmed, " ").trim().to_owned()
}

/// The mood a word means, or "" when it is not one of them.
pub fn mood_of(word: &str) -> String {
    let w = clean(word);
    if w.is_empty() {
        return String::new();
    }
    if MOODS.contains(&w.as_str()) {
        return w;
    }
    for (mood, list) in WORDS {
        if list.iter().any(|x| clean(x) == w) {
            return mood.to_owned();
        }
    }
    String::new()
}

/// `{ text, mood }`: the tag is removed whatever the word, an unknown word just gives no mood.
pub fn parse(raw: &str) -> Value {
    let mut mood = String::new();
    let without = tag_re().replace_all(raw, |caps: &regex::Captures| {
        let found = mood_of(caps.get(1).map(|m| m.as_str()).unwrap_or(""));
        if !found.is_empty() {
            mood = found;
        }
        ""
    });
    // Node: /[ \t]+\n/g then /\n{3,}/g then trim (the line breaks of an answer are kept)
    let text = crate::regex_once::optional_regex(r"[ \t]+\n")
        .unwrap()
        .replace_all(&without, "\n");
    let text = crate::regex_once::optional_regex(r"\n{3,}")
        .unwrap()
        .replace_all(&text, "\n\n");
    json!({ "text": text.trim(), "mood": mood })
}

/// Added to Jarvis's orders only when the switch is on (Réglages > Général).
pub fn prompt_section() -> &'static str {
    PROMPT
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_a_mood_in_any_language() {
        assert_eq!(mood_of("content"), "happy");
        assert_eq!(mood_of("désolé"), "sorry");
        assert_eq!(mood_of("Calme."), "calm");
        assert_eq!(mood_of("glücklich"), "happy");
        assert_eq!(mood_of("atención"), "alert");
        assert_eq!(mood_of("счастлив"), "happy");
        assert_eq!(mood_of("Zorg"), "");
        assert_eq!(mood_of(""), "");
    }

    #[test]
    fn takes_the_tag_out_and_keeps_the_mood() {
        let r = parse("Bonjour ! [[HUMEUR: désolé]]");
        assert_eq!(r["text"], "Bonjour !");
        assert_eq!(r["mood"], "sorry");
        // an unknown word: the tag still goes, no mood
        let r = parse("a\n\n\n\nb  [[MOOD: Zorg]]");
        assert_eq!(r["text"], "a\n\nb");
        assert_eq!(r["mood"], "");
        // no tag at all
        let r = parse("Salut");
        assert_eq!(r["text"], "Salut");
        assert_eq!(r["mood"], "");
    }

    #[test]
    fn drops_the_combining_marks_but_keeps_the_other_letters() {
        assert_eq!(clean("Désolée !"), "desolee");
        assert_eq!(clean("  Content  "), "content");
        assert_eq!(clean("Œuvre"), "œuvre");
        assert_eq!(clean("Ø"), "ø");
    }
}
