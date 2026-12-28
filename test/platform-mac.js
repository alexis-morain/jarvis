// Plain node check of public/platform.js with public/i18n.js: on a Mac the page says "Mac" where its own texts say
// "PC", in every language, and keeps showing the Mac key names. Only the sentences of the app are renamed: a title,
// a file name or a proposal written by the user keeps its "PC". Elsewhere the texts stay as written.
// Run: node test/platform-mac.js
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const pub = path.join(__dirname, "..", "public");
const read = (f) => fs.readFileSync(path.join(pub, f), "utf8");
function load(platform, lang = "fr") {
  const document = { documentElement: { dataset: {} }, readyState: "loading", addEventListener() {}, write() {} };
  const ctx = { document, navigator: { platform }, location: { href: "http://localhost/", host: "localhost" }, AbortSignal, URL, fetch: () => new Promise(() => {}),
    localStorage: { getItem: (k) => (k === "nemos.lang" ? lang : null) }, matchMedia: () => ({ matches: false }), open() {} };
  ctx.window = ctx;
  vm.createContext(ctx);
  vm.runInContext(read("i18n.js"), ctx);
  if (lang !== "fr" && lang !== "en") vm.runInContext(read("i18n-" + lang + ".js"), ctx);
  vm.runInContext(read("platform.js"), ctx);
  return ctx;
}

const mac = load("MacIntel");
const fr = (a, b) => assert.strictEqual(mac.pageText(a), b);
const same = (s) => assert.strictEqual(mac.pageText(s), s);
fr("Sur ce PC", "Sur ce Mac");
fr("Modèles sur ce PC", "Modèles sur ce Mac");
fr("  Sur ce PC\n", "  Sur ce Mac\n");
fr("Tout reste sur ton PC, sauf ce que Nemos envoie à l'IA choisie pour te répondre.", "Tout reste sur ton Mac, sauf ce que Nemos envoie à l'IA choisie pour te répondre.");
// a sentence with a variable part: what the brackets caught is not renamed
fr("Nemos 1.71.0 · assistant vocal gratuit, tes données restent sur ton PC.", "Nemos 1.71.0 · assistant vocal gratuit, tes données restent sur ton Mac.");
fr("✓ Téléchargé : Support PC.md", "✓ Téléchargé : Support PC.md");
// the user's own words: a proposal to approve, an event, the title of a conversation, a summary template
same("Commander un PC portable");
same("Choisir PC ou Mac");
same("PC ou Mac ?");
same("Support PC");
// a path quoted by a card to approve is shown as it will be used, whatever the system
const quoted = "Écrire dans « Mail » : « C:\\Users\\Paul\\Documents\\devis.pdf »";
same(quoted);
assert.strictEqual(load("Linux x86_64").pageText(quoted), quoted);
// only the word itself
same("Son en PCM 16 bits");
same("Sur ton ordinateur");
// a piece of a sentence the page builds itself goes through tr()
assert.strictEqual(mac.tr("Sur ce PC"), "Sur ce Mac");
assert.strictEqual(mac.tr("Commander un PC portable"), "Commander un PC portable");
// the key names are still the Mac's, in any text
assert.strictEqual(mac.macKeys("Ctrl + Maj + Espace"), "⌃ + ⇧ + Espace");
assert.strictEqual(mac.pageText("Ctrl + Maj + Espace"), "⌃ + ⇧ + Espace");

// the translations keep the word "PC": renamed as they are put on the page, plural included
const en = load("MacIntel", "en");
assert.strictEqual(en.tr("Sur ce PC"), "On this Mac");
assert.strictEqual(en.tr("Nemos 1.71.0 · assistant vocal gratuit, tes données restent sur ton PC."), "Nemos 1.71.0 · free voice assistant, your data stays on your Mac.");
assert.strictEqual(en.tr("✓ Téléchargé : Support PC.md"), "✓ Downloaded: Support PC.md");
assert.strictEqual(en.tr("Commander un PC portable"), "Commander un PC portable");
// already translated by i18n.js: the second pass leaves the user's words alone
assert.strictEqual(en.pageText("Buy a PC laptop"), "Buy a PC laptop");
const de = load("MacIntel", "de");
assert.strictEqual(de.tr("Sur ce PC"), "Auf diesem Mac");
for (const l of ["en", "de", "pt", "ja", "bn"]) {
  const w = l === "en" ? en : l === "de" ? de : load("MacIntel", l);
  const left = Object.keys(w.I18N_PACKS[l] ? w.I18N_PACKS[l].strings : {}).concat(l === "en" ? ["Sur ce PC", "Modèles sur ce PC"] : [])
    .filter((k) => k === k.trim() && /(^|[^\wÀ-ÿ])PCs?(?![\wÀ-ÿ])/.test(w.tr(k)));   // tr() looks a text up without the spaces around it
  assert.deepStrictEqual(left, [], l + ": texts that still say PC on a Mac");
}

// the places that hold what the user wrote (a title, the name of a template) or an answer: the word stays theirs there,
// even when the text is, letter for letter, a sentence of the app. One list for both passes, kept by i18n.js.
const zones = mac.userContent;
assert.ok(typeof zones === "string" && zones.includes("#session-label") && zones.includes("#tpl-list .tpl-name"), "i18n.js gives its list of the user's content, in French too");
const platformSrc = read("platform.js");
const theirs = (platformSrc.match(/const THEIRS = (.+);/) || [])[1] || "";
assert.ok(/window\.userContent/.test(theirs), "platform.js keeps the words of the places i18n.js protects");
for (const z of ["#drawer-title", "#summary-template", ".compare-side .md", "#skill-list strong"]) assert.ok(theirs.includes(z), "platform.js keeps the words of " + z);
assert.ok(/theirs\(p\) \? keys\(v\) : swap\(v\)/.test(platformSrc), "the page pass renames no word in those places (the key names still are the Mac's)");

// a tooltip that repeats a name kept as written (the title of a conversation in the left panel) is that name: not renamed either
const doEl = platformSrc.slice(platformSrc.indexOf("function doEl("), platformSrc.indexOf("function walk("));
const ownName = (platformSrc.match(/const ownName = (.+);/) || [])[1] || "";
assert.ok(ownName, "platform.js knows a tooltip that repeats a name of the user");
{
  const kept = { textContent: "Ce PC" };
  const el = { querySelectorAll: (sel) => (sel === "[data-noi18n]" ? [kept] : []) };
  const fn = vm.runInNewContext("(" + ownName + ")", {});
  assert.strictEqual(fn(el, "Ce PC"), true, "a title that repeats the name shown inside is the user's");
  assert.strictEqual(fn(el, "Sur ce PC"), false, "another tooltip of the same element is the app's");
  assert.strictEqual(fn({ querySelectorAll: () => [] }, "Ce PC"), false, "a tooltip alone is a text of the app");
}
assert.ok(/if \(t !== v && ownName\(el, v\)\) t = keys\(v\);/.test(doEl), "the page pass renames no word in a tooltip that is the user's");

// the name of a template the user made is not looked up either, where the note shows it
assert.ok(/tpl\.builtin === false \? tpl\.name : tr\(tpl\.name\)/.test(read("notes.js")), "notes.js keeps the name of the user's own template");

// ...nor in the list of the settings: the name of the user's own template carries the class the list of i18n.js names
assert.ok(/if \(!t\.builtin\) name\.className = "tpl-name";/.test(read("templates-ui.js")), "templates-ui.js marks the name of the user's own template");

// ...nor is the name of the folder an agent works in: a folder called "Ce PC" keeps its name (in the other languages too,
// where it was translated). Without a folder the place holds a sentence of the app, "Aucun dossier".
{
  const src = read("agents-ui.js");
  const body = src.slice(src.indexOf("function renderFolder()"), src.indexOf('$("ag-folder-pick")'));
  const p = { dataset: {}, classList: { toggle() {} }, set textContent(v) { this.shown = v; this.keptAsWritten = "noi18n" in this.dataset; } };
  const nodes = { "ag-folder": p, "ag-folder-clear": {}, "ag-about": { replaceChildren() {}, append() {} } };
  const run = (folder) => vm.runInNewContext("let folder = " + JSON.stringify(folder) + ", editingBuiltin = false;\n" + body + "\nrenderFolder();",
    { $: (id) => nodes[id], T: (s) => "tr(" + s + ")", lastPart: (f) => f.split("/").pop(), el: () => ({}), own: () => ({}) });
  run("/Users/moi/Ce PC");
  assert.strictEqual(p.shown, "Ce PC");
  assert.strictEqual(p.keptAsWritten, true, "the name of the folder is marked as the user's before it is shown");
  run("");
  assert.strictEqual(p.shown, "tr(Aucun dossier)");
  assert.strictEqual(p.keptAsWritten, false, "without a folder, the sentence of the app is translated as before");
}

// a Linux computer is a PC, and nothing is looked up for it
const linux = load("Linux x86_64");
assert.strictEqual(linux.pageText("Sur ce PC"), "Sur ce PC");
assert.strictEqual(linux.tr("Sur ce PC"), "Sur ce PC");
assert.strictEqual(load("Linux x86_64", "en").tr("Sur ce PC"), "On this PC");
// Windows has no text pass at all
const win = load("Win32");
assert.strictEqual(win.pageText, undefined);
assert.strictEqual(load("Win32", "en").tr("Sur ce PC"), "On this PC");
console.log("platform-mac: ok");
