// Keyboard shortcuts of Jarvis.exe, kept in raccourcis.json: the launcher rereads the file when it changes.
// A shortcut is a string of keys joined by "+": "Ctrl+Win". A tap shortcut ending with its last key repeated
// ("Ctrl+Win+Win") means: hold the other keys and press that key twice.
const fs = require("fs");
const path = require("path");

const FILE = "raccourcis.json";
const MODS = ["Ctrl", "Alt", "Shift", "Win"];
// #349: Ctrl + Windows is the dictation (into the field in front, in Jarvis too), Ctrl + Space talks to Jarvis in the Dialogue.
// The field names talk/handsfree are kept for the dictation so that a saved raccourcis.json keeps its meaning for Jarvis.exe.
const DEFAULTS = { talk: "Ctrl+Win", handsfree: "Ctrl+Win+Win", dialog: "Ctrl+Space", dialogfree: "Ctrl+Space+Space", assistant: "Alt+Win" };
// hold: active while the keys stay down; tap: fires on a press (or a double press) and release.
const KINDS = { talk: "hold", handsfree: "tap", dialog: "hold", dialogfree: "tap", assistant: "hold" };
const NAMES = { talk: "Dicter", handsfree: "Dictée continue", dialog: "Parler à Jarvis", dialogfree: "Mains libres", assistant: "Assistant" };

const isKey = (t) => /^([A-Z]|[0-9]|F([1-9]|1[0-9]|2[0-4])|Space)$/.test(t);
const isMod = (t) => MODS.includes(t);
const isFn = (t) => /^F\d+$/.test(t);
const sortMods = (list) => list.slice().sort((a, b) => (isMod(a) ? MODS.indexOf(a) : 9) - (isMod(b) ? MODS.indexOf(b) : 9));

// { keys: distinct keys, trigger, double } or { error }
function parse(str) {
  const tokens = String(str || "").split("+").map((t) => t.trim()).filter(Boolean)
    .map((t) => ({ ctrl: "Ctrl", control: "Ctrl", alt: "Alt", shift: "Shift", maj: "Shift", win: "Win", windows: "Win", meta: "Win", space: "Space", espace: "Space" })[t.toLowerCase()] || t.toUpperCase());
  if (!tokens.length) return { keys: [] };
  for (const t of tokens) if (!isMod(t) && !isKey(t)) return { error: "Touche non prise en charge : utilise Ctrl, Alt, Maj, Windows, une lettre, un chiffre, Espace ou F1 à F24." };
  let double = false;
  if (tokens.length > 1 && tokens[tokens.length - 1] === tokens[tokens.length - 2]) { double = true; tokens.pop(); }
  if (new Set(tokens).size !== tokens.length) return { error: "Une touche est répétée : seule la dernière peut l'être, pour un double appui." };
  const trigger = tokens[tokens.length - 1];
  return { keys: tokens, trigger, double };
}

function format(p) {
  if (!p.keys.length) return "";
  if (!p.double) return sortMods(p.keys).join("+");
  const held = sortMods(p.keys.filter((k) => k !== p.trigger));
  return [...held, p.trigger, p.trigger].join("+");
}

// French error, or "" when the keys can be used for this kind of shortcut.
function problem(kind, p) {
  if (p.error) return p.error;
  if (!p.keys.length) return kind === "talk" ? "Le raccourci pour dicter est obligatoire." : "";
  if (p.double && KINDS[kind] === "hold") return "Ce raccourci se maintient : appuie sur les touches ensemble, sans en répéter une.";
  if (p.keys.length > 4) return "Quatre touches au maximum.";
  const keys = p.keys.filter((k) => !isMod(k)), mods = p.keys.filter(isMod);
  if (keys.length > 1) return "Une seule touche en plus de Ctrl, Alt, Maj ou Windows.";
  // Space with a single Ctrl, Alt or Windows is allowed (Ctrl + Space, #349): it types nothing on its own
  const spaceOk = keys[0] === "Space" && mods.length === 1 && mods[0] !== "Shift";
  if (keys.length && !isFn(keys[0]) && !spaceOk && (mods.length < 2 || !mods.some((m) => m !== "Shift")))
    return "Avec une lettre, un chiffre ou Espace, ajoute au moins deux touches parmi Ctrl, Alt, Maj et Windows : sinon le raccourci gênerait la frappe.";
  if (!keys.length) {
    if (mods.length < 2 && !(p.double && mods.length === 1 && mods[0] !== "Shift" && mods[0] !== "Win")) return "Choisis au moins deux touches.";
    const set = mods.slice().sort().join("+");
    if (set === "Alt+Ctrl") return "Ctrl + Alt fait aussi AltGr : ajoute une autre touche.";
    if (set === "Alt+Shift" || set === "Ctrl+Shift") return "Alt + Maj et Ctrl + Maj changent la langue du clavier : choisis une autre combinaison.";
  }
  return "";
}

const setOf = (p) => p.keys.slice().sort().join("+");

// First clash between two shortcuts, as { field, error }, or null.
// Holding and double-pressing the same keys are told apart (that is the default), but not holding and a single press.
// changed: the fields just edited, named first so the message points at them.
function conflict(all, changed = []) {
  const fields = Object.keys(DEFAULTS).filter((f) => all[f]);
  for (let i = 0; i < fields.length; i++) {
    for (let j = 0; j < i; j++) {
      const a = parse(all[fields[i]]), b = parse(all[fields[j]]);
      if (setOf(a) !== setOf(b)) continue;
      const ka = KINDS[fields[i]], kb = KINDS[fields[j]];
      if (ka !== kb && (a.double || b.double)) continue;
      if (ka === "tap" && kb === "tap" && a.double !== b.double) continue;
      const [mine, other] = changed.includes(fields[j]) && !changed.includes(fields[i]) ? [fields[j], fields[i]] : [fields[i], fields[j]];
      return { field: mine, error: `Ce raccourci est déjà pris par « ${NAMES[other]} ».` };
    }
  }
  return null;
}

function read(dataDir) {
  let saved = {};
  try { saved = JSON.parse(fs.readFileSync(path.join(dataDir, FILE), "utf8")) || {}; } catch (_) {}
  const out = {};
  for (const f of Object.keys(DEFAULTS)) {
    const v = typeof saved[f] === "string" ? saved[f] : DEFAULTS[f];
    const p = parse(v);
    out[f] = problem(f, p) ? DEFAULTS[f] : format(p);
  }
  return out;
}

// patch: some of { talk, handsfree, dialog, dialogfree, assistant }; "" turns a shortcut off (except talk).
function save(dataDir, patch) {
  const next = read(dataDir);
  for (const f of Object.keys(DEFAULTS)) {
    if (!patch || typeof patch[f] !== "string") continue;
    const p = parse(patch[f]);
    const err = problem(f, p);
    if (err) return { field: f, error: err };
    next[f] = format(p);
  }
  const c = conflict(next, Object.keys(patch || {}));
  if (c) return c;
  fs.mkdirSync(dataDir, { recursive: true });
  // Written aside then renamed, so Jarvis.exe never reads half a file.
  const file = path.join(dataDir, FILE), text = JSON.stringify(next, null, 2);
  try {
    fs.writeFileSync(file + ".tmp", text, "utf8");
    fs.renameSync(file + ".tmp", file);
  } catch (_) {
    fs.writeFileSync(file, text, "utf8");
  }
  return { shortcuts: next };
}

module.exports = { FILE, DEFAULTS, KINDS, parse, format, problem, conflict, read, save };
