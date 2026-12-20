// Simple orders understood without any AI (#528): "descends", "onglet suivant", "ouvre Excel". The
// whole sentence must be one of these, else nothing: at the least doubt the model answers, as before.
// local-tools.js decides whether the order may run. Port of quick-orders.js.

use std::collections::HashMap;

use regex::Regex;
use serde_json::{json, Value};
use unicode_normalization::UnicodeNormalization;

const DOWN: &str = "descends|descend|defile vers le bas|fais defiler vers le bas|plus bas|page suivante|scroll down|go down|page down|baja|desplazate hacia abajo|mas abajo|runter|nach unten|scroll runter|nach unten scrollen|scorri in basso|scorri giu|vai giu|desce|rola para baixo|mais para baixo|вниз|прокрути вниз|листай вниз|向下滚动|往下|向下翻|下にスクロール|下へ|下にスクロールして|नीचे जाओ|नीचे स्क्रॉल करो|নিচে যাও|নিচে স্ক্রল করো|انزل|مرر للاسفل|الى الاسفل";
const UP: &str = "remonte|monte|defile vers le haut|fais defiler vers le haut|plus haut|page precedente|scroll up|go up|page up|sube|desplazate hacia arriba|mas arriba|hoch|nach oben|scroll hoch|nach oben scrollen|scorri in alto|scorri su|vai su|sobe|rola para cima|mais para cima|вверх|прокрути вверх|листай вверх|向上滚动|往上|向上翻|上にスクロール|上へ|上にスクロールして|ऊपर जाओ|ऊपर स्क्रॉल करो|উপরে যাও|উপরে স্ক্রল করো|اصعد|مرر للاعلى|الى الاعلى";
const NEXT: &str = "onglet suivant|l onglet suivant|va a l onglet suivant|passe a l onglet suivant|next tab|go to the next tab|pestana siguiente|siguiente pestana|nachster tab|nachste registerkarte|scheda successiva|prossima scheda|proxima aba|proximo separador|separador seguinte|следующая вкладка|下一个标签页|下一个标签|次のタブ|अगला टैब|পরের ট্যাব|التبويب التالي|علامه التبويب التاليه|علامة التبويب التالية";
const PREVIOUS: &str = "onglet precedent|l onglet precedent|va a l onglet precedent|reviens a l onglet precedent|previous tab|go to the previous tab|pestana anterior|vorheriger tab|vorherige registerkarte|scheda precedente|aba anterior|separador anterior|предыдущая вкладка|上一个标签页|上一个标签|前のタブ|पिछला टैब|আগের ট্যাব|التبويب السابق|علامة التبويب السابقة";
const TAB: &str = "nouvel onglet|ouvre un nouvel onglet|new tab|open a new tab|nueva pestana|abre una nueva pestana|neuer tab|offne einen neuen tab|nuova scheda|apri una nuova scheda|nova aba|novo separador|abre uma nova aba|новая вкладка|открой новую вкладку|新标签页|打开新标签页|新しいタブ|新しいタブを開いて|नया टैब|नया टैब खोलो|নতুন ট্যাব|নতুন ট্যাব খোলো|تبويب جديد|افتح تبويبا جديدا";

fn clean(t: &str) -> String {
    let lower = t.to_lowercase();
    let decomposed: String = lower.nfd().collect();
    let stripped: String = decomposed
        .chars()
        .filter(|c| !matches!(*c as u32, 0x0300..=0x036f | 0x0653..=0x0655))
        .collect();
    let nfc: String = stripped.nfc().collect();
    let spaced = Regex::new(r"[^\p{L}\p{M}\p{N}+.]+")
        .unwrap()
        .replace_all(&nfc, " ");
    Regex::new(r"\.+(\s|$)")
        .unwrap()
        .replace_all(&spaced, "$1")
        .trim()
        .to_owned()
}

fn table() -> HashMap<String, &'static str> {
    let mut out = HashMap::new();
    for (key, list) in [
        ("down", DOWN),
        ("up", UP),
        ("next", NEXT),
        ("previous", PREVIOUS),
        ("tab", TAB),
    ] {
        for s in list.split('|') {
            out.insert(clean(s), key);
        }
    }
    out
}

fn args_of(key: &str) -> Value {
    match key {
        "down" => json!({ "action": "defiler", "sens": "bas" }),
        "up" => json!({ "action": "defiler", "sens": "haut" }),
        "next" => json!({ "action": "touche", "touche": "ctrl+tab" }),
        "previous" => json!({ "action": "touche", "touche": "ctrl+shift+tab" }),
        "tab" => json!({ "action": "touche", "touche": "ctrl+t" }),
        _ => json!({}),
    }
}

/// Is it, exactly, an app the user allowed? -> `{ tool, args }` or nothing.
pub fn parse(text: &str, is_app: &dyn Fn(&str) -> bool) -> Option<Value> {
    if text.chars().count() > 80 || text.contains(['\r', '\n']) {
        return None;
    }
    let mut s = clean(text);
    s = Regex::new(r"^(?:(?:ok|hey|dis|eh) )?jarvis ")
        .unwrap()
        .replace(&s, "")
        .into_owned();
    s = Regex::new(r" (?:s il te plait|s il vous plait|stp|please|por favor|bitte|per favore|пожалуйста|من فضلك|कृपया|দয়া করে)$")
        .unwrap()
        .replace(&s, "")
        .into_owned();
    if let Some(key) = table().get(&s) {
        let mut args = args_of(key);
        if let Some(o) = args.as_object_mut() {
            o.insert("fenetre".into(), json!("active"));
        }
        return Some(json!({ "tool": "pc-clavier", "args": args }));
    }
    let open = Regex::new(r"^(?:ouvre(?: moi)?|lance(?: moi)?|demarre|open|launch|start|abre|abrir|offne|starte|apri|avvia|открой|запусти|افتح|شغل) (?:(?:l appli(?:cation)?|le logiciel|the app|the|le|la|el|il|la app|la aplicacion|die app|l app|o app|приложение|تطبيق) )?(.+)$").unwrap();
    let open_end = [
        Regex::new(r"^(?:打开|启动)(.+)$").unwrap(),
        Regex::new(r"^(.+?)(?:を開いて|を起動して)$").unwrap(),
        Regex::new(r"^(.+) (?:खोलो|খোলো|চালু করো)$").unwrap(),
    ];
    let mut candidates: Vec<&Regex> = vec![&open];
    candidates.extend(open_end.iter());
    for re in candidates {
        if let Some(c) = re.captures(&s) {
            if let Some(m) = c.get(1) {
                let name = m.as_str().trim();
                if is_app(name) {
                    return Some(json!({ "tool": "pc-ouvrir", "args": { "cible": name } }));
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn yes(name: &str) -> bool {
        name.eq_ignore_ascii_case("excel")
    }

    #[test]
    fn understands_a_scroll_or_a_tab() {
        let r = parse("descends", &yes).unwrap();
        assert_eq!(r["tool"], "pc-clavier");
        assert_eq!(r["args"]["action"], "defiler");
        assert_eq!(r["args"]["fenetre"], "active");
        let r = parse("onglet suivant", &yes).unwrap();
        assert_eq!(r["args"]["touche"], "ctrl+tab");
    }

    #[test]
    fn understands_an_open_order_only_for_an_allowed_app() {
        let r = parse("ouvre Excel", &yes).unwrap();
        assert_eq!(r["tool"], "pc-ouvrir");
        assert_eq!(r["args"]["cible"], "excel");
        assert!(parse("ouvre Excel", &|_| false).is_none());
    }

    #[test]
    fn refuses_anything_else() {
        assert!(parse("raconte-moi une blague", &yes).is_none());
        assert!(parse("descends\n", &yes).is_none());
    }
}
