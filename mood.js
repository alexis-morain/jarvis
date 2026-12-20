// The sphere's mood (#523): the AI picks one in its own answer with a [[HUMEUR: …]] tag, at no extra call.
// The tag is stripped here, before anything else reads the text: it is never spoken, saved, copied nor shown.
// Synonyms are accepted in the languages of the interface; anything else is ignored without error (no mood).
const MOODS = ["calm", "happy", "curious", "sorry", "alert"];
const WORDS = {
  calm: ["calm", "calme", "calmee", "serein", "sereine", "pose", "posee", "tranquille", "zen", "apaise", "apaisee", "relaxed", "peaceful", "serene", "ruhig", "gelassen", "tranquilo", "tranquila", "calmo", "calma", "sereno", "serena", "tranquillo", "спокойно", "спокойный", "平静", "落ち着いた", "शांत", "শান্ত", "هادئ"],
  happy: ["happy", "content", "contente", "heureux", "heureuse", "joyeux", "joyeuse", "ravi", "ravie", "joy", "glad", "cheerful", "pleased", "delighted", "froh", "frohlich", "glucklich", "feliz", "alegre", "contente", "felice", "счастлив", "счастлива", "радостно", "рад", "开心", "高兴", "快乐", "嬉しい", "楽しい", "खुश", "খুশি", "سعيد", "سعيدة"],
  curious: ["curious", "curieux", "curieuse", "interesse", "interessee", "intrigue", "intriguee", "interested", "intrigued", "inquisitive", "neugierig", "interessiert", "curioso", "curiosa", "интересно", "любопытно", "любопытный", "好奇", "好奇的", "興味深い", "気になる", "उत्सुक", "কৌতূহলী", "فضولي", "فضولية"],
  sorry: ["sorry", "sad", "apologetic", "regret", "desole", "desolee", "triste", "navre", "navree", "dole", "dolee", "leid", "traurig", "entschuldigung", "lo siento", "arrepentido", "apenado", "dispiaciuto", "mi dispiace", "извини", "извините", "жаль", "грустно", "печально", "抱歉", "对不起", "难过", "ごめんなさい", "申し訳ない", "悲しい", "माफ", "माफ़ी", "दुखी", "দুঃখিত", "أعتذر", "آسف", "حزين"],
  alert: ["alert", "alerte", "attention", "vigilant", "vigilante", "prudent", "prudente", "urgent", "urgence", "warning", "careful", "caution", "achtung", "warnung", "vorsicht", "alerta", "atencion", "cuidado", "attenzione", "allerta", "allarme", "внимание", "осторожно", "тревога", "注意", "警告", "警戒", "सावधान", "चेतावनी", "সতর্ক", "সতর্কতা", "تحذير", "انتبه", "احترس"],
};
// [[HUMEUR: mot]] or [[MOOD: mot]]; the tag is removed whatever the word (unknown words are ignored, no error).
const TAG = /\[\[\s*(?:HUMEUR|MOOD)\s*[:=]\s*([^\]\n]{0,60}?)\s*\]\]/gi;
const clean = (w) => String(w || "").toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/[.!?,;:]+$/g, "").replace(/\s+/g, " ").trim();
function moodOf(word) {
  const w = clean(word);
  if (!w) return "";
  if (MOODS.includes(w)) return w;
  for (const m of MOODS) if (WORDS[m].some((x) => clean(x) === w)) return m;
  return "";
}
// -> { text (tag removed), mood ("" if none or not recognised) }
function parse(raw) {
  let mood = "";
  const text = String(raw || "").replace(TAG, (_, word) => { const m = moodOf(word); if (m) mood = m; return ""; })
    .replace(/[ \t]+\n/g, "\n").replace(/\n{3,}/g, "\n\n").trim();
  return { text, mood };
}
// Added to Jarvis's orders only when the switch is on (Réglages > Général).
function promptSection() {
  return `\n\nHUMEUR DE LA SPHÈRE : à la toute fin de ta réponse, ajoute une seule balise [[HUMEUR: …]] avec l'une de ces cinq humeurs selon le ton de ta réponse : calme, content, curieux, désolé, alerte. Exemple : [[HUMEUR: content]]. Elle n'est jamais lue à voix haute ni montrée : ne l'explique pas et ne la mets pas dans une phrase.`;
}
module.exports = { MOODS, moodOf, parse, promptSection };
