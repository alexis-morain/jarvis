pub const LANGUAGES: [(&str, &str, &str); 12] = [
    ("fr", "français", "French"),
    ("en", "anglais", "English"),
    ("es", "espagnol", "Spanish"),
    ("de", "allemand", "German"),
    ("it", "italien", "Italian"),
    ("pt", "portugais", "Portuguese"),
    ("ru", "russe", "Russian"),
    ("zh", "chinois mandarin (simplifié)", "Simplified Chinese"),
    ("ja", "japonais", "Japanese"),
    ("hi", "hindi", "Hindi"),
    ("bn", "bengali", "Bengali"),
    ("ar", "arabe", "Arabic"),
];

pub fn is_language(code: &str) -> bool {
    LANGUAGES.iter().any(|(id, _, _)| *id == code)
}

pub fn language_name(code: &str) -> String {
    LANGUAGES
        .iter()
        .find(|(id, _, _)| *id == code)
        .map(|(_, fr, en)| format!("{fr} ({en})"))
        .unwrap_or_else(|| "français".to_owned())
}

pub fn answer_in(code: &str) -> String {
    if is_language(code) && code != "fr" {
        let name = language_name(code);
        format!("\n\nLANGUE : l'utilisateur a choisi la langue {name}. Réponds et rédige TOUJOURS en {name}, même si ces instructions sont en français.")
    } else {
        String::new()
    }
}
