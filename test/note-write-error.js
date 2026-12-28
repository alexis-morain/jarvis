// A note the disk refused must not read "Enregistré", and a note that was not created must not be opened.
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const src = fs.readFileSync(path.join(__dirname, "..", "public", "notes.js"), "utf8");

const body = (name) => {
  const start = src.indexOf("async function " + name + "(");
  assert.ok(start >= 0, name + " introuvable");
  return src.slice(start, src.indexOf("\n}\n", start));
};

// "+ Nouvelle note": the answer is checked before the note is shown
const create = body("newNote");
const check = create.indexOf("note.error");
assert.ok(check >= 0, "newNote ne regarde pas l'erreur du serveur");
assert.ok(check < create.indexOf("showNote(note)"), "newNote ouvre la note avant de regarder l'erreur");
assert.ok(/alert\(/.test(create.slice(check, create.indexOf("showNote(note)"))), "newNote ne dit rien à l'utilisateur");

// typing: a server error keeps the text "to save", so that leaving the note tries again
const save = body("saveNow");
assert.ok(/r\.ok \? "Enregistré" : "Non enregistré"/.test(save), "saveNow n'affiche plus l'état");
assert.ok(/r\.status >= 500\) dirty = true/.test(save), "saveNow oublie le texte après un refus du disque");

// the answer to a write belongs to the note that was sent: when another note has been opened meanwhile,
// a refusal neither marks that one "to save" (it would be written again for nothing) nor is said about it
(async () => {
  const vm = require("vm");
  const run = async ({ answer, leave }) => {
    let settle;
    const sent = new Promise((ok, ko) => { settle = () => (answer ? ok(answer) : ko(new Error("down"))); });
    const saved = { textContent: "" };
    const ctx = {
      openNote: { id: "alpha" }, dirty: true, saveTurn: 0, noteSaveTimer: null, editor: {}, clearTimeout() {}, updateSynthPill() {},
      htmlToMd: () => "texte", $: (id) => (id === "note-title" ? { value: "Alpha" } : saved), fetch: () => sent,
    };
    vm.runInNewContext(save + "\n}", ctx);
    const done = ctx.saveNow();
    if (leave) { ctx.openNote = { id: leave === "back" ? "alpha" : "beta" }; ctx.dirty = false; saved.textContent = ""; }
    settle();
    await done;
    return { dirty: ctx.dirty, said: saved.textContent };
  };
  assert.deepStrictEqual(await run({ answer: { ok: false, status: 500 } }), { dirty: true, said: "Non enregistré" });
  assert.deepStrictEqual(await run({ answer: { ok: true, status: 200 } }), { dirty: false, said: "Enregistré" });
  assert.deepStrictEqual(await run({ answer: null }), { dirty: true, said: "Non enregistré (moteur injoignable)" });
  assert.deepStrictEqual(await run({ answer: { ok: false, status: 500 }, leave: true }), { dirty: false, said: "" }, "un refus arrivé après un changement de note marque l'autre note");
  assert.deepStrictEqual(await run({ answer: null, leave: true }), { dirty: false, said: "" }, "une panne arrivée après un changement de note marque l'autre note");
  assert.deepStrictEqual(await run({ answer: { ok: true, status: 200 }, leave: true }), { dirty: false, said: "" }, "« Enregistré » s'affiche sur une autre note");
  // ...nor of the same note opened again meanwhile (another one, then back): it was read from the disk, it is intact
  assert.deepStrictEqual(await run({ answer: { ok: false, status: 500 }, leave: "back" }), { dirty: false, said: "" }, "un refus arrivé après la réouverture de la note la marque « à enregistrer »");
  assert.deepStrictEqual(await run({ answer: null, leave: "back" }), { dirty: false, said: "" }, "une panne arrivée après la réouverture de la note la marque « à enregistrer »");

  // two writes of the same note, the first one answered last: the state is the one of the last write sent
  const two = async (first, second) => {
    const settle = [];
    const saved = { textContent: "" };
    const ctx = {
      openNote: { id: "alpha" }, dirty: true, saveTurn: 0, noteSaveTimer: null, editor: {}, clearTimeout() {}, updateSynthPill() {},
      htmlToMd: () => "texte", $: (id) => (id === "note-title" ? { value: "Alpha" } : saved),
      fetch: () => new Promise((ok) => { settle.push(ok); }),
    };
    vm.runInNewContext(save + "\n}", ctx);
    const a = ctx.saveNow();
    ctx.dirty = true;
    const b = ctx.saveNow();
    settle[1](second); await b;
    settle[0](first); await a;
    return { dirty: ctx.dirty, said: saved.textContent };
  };
  const no = { ok: false, status: 500 }, yes = { ok: true, status: 200 };
  assert.deepStrictEqual(await two(no, yes), { dirty: false, said: "Enregistré" }, "un refus plus ancien, arrivé après, contredit l'écriture réussie");
  assert.deepStrictEqual(await two(yes, no), { dirty: true, said: "Non enregistré" }, "une réussite plus ancienne, arrivée après, cache le refus de la dernière écriture");
  console.log("note-write-error : ok");
})().catch((e) => { console.error(e); process.exit(1); });

// a text the disk refused belongs to its note: opening another one must not write it there
const show = src.slice(src.indexOf("function showNote("), src.indexOf("\n}\n", src.indexOf("function showNote(")));
// ...nor into the same note opened again: the page then shows what was read from the disk, there is nothing to write
assert.ok(/\n  dirty = false;\n/.test(show), "showNote garde « à enregistrer » alors que la page montre ce qui vient d'être lu");
assert.ok(show.indexOf("dirty = false") < show.indexOf("openNote = note"), "showNote change de note avant d'oublier le texte en attente");

// the call window: no note, no recording (an answer without id must not reach /api/meeting/start)
const call = fs.readFileSync(path.join(__dirname, "..", "public", "call.js"), "utf8");
assert.ok(!/\)\)\.id;/.test(call), "call.js lit l'id d'une note sans regarder l'erreur");
const made = call.slice(call.indexOf("const created ="), call.indexOf("\n  };\n", call.indexOf("const created =")));
assert.ok(/r\.error/.test(made) && /throw new Error/.test(made), "call.js ne s'arrête pas quand la note n'a pas été créée");
assert.ok(call.indexOf("await noteForNow()") < call.indexOf('"/api/meeting/start"'), "call.js démarre avant d'avoir la note");

// the messages exist in every language
const said = create.match(/"Impossible d'enregistrer\."/);
assert.ok(said, "message de repli absent");
assert.ok(made.includes('"Impossible d\'enregistrer."'), "call.js : message de repli absent");
for (const f of fs.readdirSync(path.join(__dirname, "..", "public")).filter((n) => /^i18n(-\w+)?\.js$/.test(n))) {
  const pack = fs.readFileSync(path.join(__dirname, "..", "public", f), "utf8");
  for (const key of ["Impossible d'enregistrer.", "Nemos ne peut pas écrire dans ce dossier. Choisis-en un autre."]) {
    assert.ok(pack.includes(JSON.stringify(key)), f + " : " + key);
  }
}
