// Simple orders understood without any AI (#528): "descends", "onglet suivant", "ouvre Excel". The whole sentence must be one
// of these, else null: at the least doubt the model answers, as before. local-tools.js decides whether the order may run.
const SETS = {
  down: ["descends", "descend", "defile vers le bas", "fais defiler vers le bas", "plus bas", "page suivante", "scroll down", "go down", "page down", "baja", "desplazate hacia abajo", "mas abajo", "runter", "nach unten", "scroll runter", "nach unten scrollen",
    "scorri in basso", "scorri giu", "vai giu", "desce", "rola para baixo", "mais para baixo", "вниз", "прокрути вниз", "листай вниз", "向下滚动", "往下", "向下翻", "下にスクロール", "下へ", "下にスクロールして", "नीचे जाओ", "नीचे स्क्रॉल करो", "নিচে যাও", "নিচে স্ক্রল করো", "انزل", "مرر للاسفل", "الى الاسفل"],
  up: ["remonte", "monte", "defile vers le haut", "fais defiler vers le haut", "plus haut", "page precedente", "scroll up", "go up", "page up", "sube", "desplazate hacia arriba", "mas arriba", "hoch", "nach oben", "scroll hoch", "nach oben scrollen",
    "scorri in alto", "scorri su", "vai su", "sobe", "rola para cima", "mais para cima", "вверх", "прокрути вверх", "листай вверх", "向上滚动", "往上", "向上翻", "上にスクロール", "上へ", "上にスクロールして", "ऊपर जाओ", "ऊपर स्क्रॉल करो", "উপরে যাও", "উপরে স্ক্রল করো", "اصعد", "مرر للاعلى", "الى الاعلى"],
  next: ["onglet suivant", "l onglet suivant", "va a l onglet suivant", "passe a l onglet suivant", "next tab", "go to the next tab", "pestana siguiente", "siguiente pestana", "nachster tab", "nachste registerkarte", "scheda successiva", "prossima scheda", "proxima aba", "proximo separador", "separador seguinte",
    "следующая вкладка", "下一个标签页", "下一个标签", "次のタブ", "अगला टैब", "পরের ট্যাব", "التبويب التالي", "علامه التبويب التاليه", "علامة التبويب التالية"],
  previous: ["onglet precedent", "l onglet precedent", "va a l onglet precedent", "reviens a l onglet precedent", "previous tab", "go to the previous tab", "pestana anterior", "vorheriger tab", "vorherige registerkarte", "scheda precedente", "aba anterior", "separador anterior",
    "предыдущая вкладка", "上一个标签页", "上一个标签", "前のタブ", "पिछला टैब", "আগের ট্যাব", "التبويب السابق", "علامة التبويب السابقة"],
  tab: ["nouvel onglet", "ouvre un nouvel onglet", "new tab", "open a new tab", "nueva pestana", "abre una nueva pestana", "neuer tab", "offne einen neuen tab", "nuova scheda", "apri una nuova scheda", "nova aba", "novo separador", "abre uma nova aba", "новая вкладка", "открой новую вкладку",
    "新标签页", "打开新标签页", "新しいタブ", "新しいタブを開いて", "नया टैब", "नया टैब खोलो", "নতুন ট্যাব", "নতুন ট্যাব খোলো", "تبويب جديد", "افتح تبويبا جديدا"],
};
const ARGS = { down: { action: "defiler", sens: "bas" }, up: { action: "defiler", sens: "haut" }, next: { action: "touche", touche: "ctrl+tab" }, previous: { action: "touche", touche: "ctrl+shift+tab" }, tab: { action: "touche", touche: "ctrl+t" } };
const OPEN = /^(?:ouvre(?: moi)?|lance(?: moi)?|demarre|open|launch|start|abre|abrir|offne|starte|apri|avvia|открой|запусти|افتح|شغل) (?:(?:l appli(?:cation)?|le logiciel|the app|the|le|la|el|il|la app|la aplicacion|die app|l app|o app|приложение|تطبيق) )?(.+)$/u;
const OPEN_END = [/^(?:打开|启动)(.+)$/u, /^(.+?)(?:を開いて|を起動して)$/u, /^(.+) (?:खोलो|খোলো|চালু করো)$/u];
const POLITE = / (?:s il te plait|s il vous plait|stp|please|por favor|bitte|per favore|пожалуйста|من فضلك|कृपया|দয়া করে)$/u;

const clean = (t) => String(t || "").toLowerCase().normalize("NFD").replace(/[̀-ͯٓ-ٕ]/g, "").normalize("NFC").replace(/[^\p{L}\p{M}\p{N}+.]+/gu, " ").replace(/\.+(?= |$)/g, "").trim();
const table = new Map(Object.entries(SETS).flatMap(([k, l]) => l.map((s) => [clean(s), k])));

// isApp(name): is it, exactly, an app the user allowed? -> { tool, args } or null
function parse(text, isApp = () => false) {
  if (typeof text !== "string" || text.length > 80 || /[\r\n]/.test(text)) return null;
  const s = clean(text).replace(/^(?:(?:ok|hey|dis|eh) )?jarvis /, "").replace(POLITE, "");
  const k = table.get(s);
  if (k) return { tool: "pc-clavier", args: { fenetre: "active", ...ARGS[k] } };
  for (const re of [OPEN, ...OPEN_END]) { const m = re.exec(s); if (m && isApp(m[1].trim())) return { tool: "pc-ouvrir", args: { cible: m[1].trim() } }; }
  return null;
}

module.exports = { parse };
