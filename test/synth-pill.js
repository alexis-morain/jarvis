// "Améliorer mes notes" is offered once the note has a text. The button was only looked at when a note opened:
// a note typed just now had to be closed and opened again to get it.
// Run: node test/synth-pill.js
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const src = fs.readFileSync(path.join(__dirname, "..", "public", "notes.js"), "utf8");
const start = src.indexOf("async function saveNow(");
assert.ok(start >= 0, "saveNow not found in notes.js");
const save = src.slice(start, src.indexOf("\n}\n", start)) + "\n}";

(async () => {
  for (const answer of [{ ok: true, status: 200 }, { ok: false, status: 500 }, null]) {
    const seen = [];
    const ctx = {
      openNote: { id: "a", notes: "" }, dirty: true, saveTurn: 0, noteSaveTimer: null, editor: {}, clearTimeout() {},
      htmlToMd: () => "ce qui vient d'être tapé", $: () => ({ value: "Titre", textContent: "" }),
      fetch: () => (answer ? Promise.resolve(answer) : Promise.reject(new Error("down"))),
    };
    // the button reads the text of the open note: it must be looked at once that text is the one on the page
    ctx.updateSynthPill = () => seen.push(ctx.openNote.notes);
    vm.runInNewContext(save, ctx);
    await ctx.saveNow();
    assert.deepStrictEqual(seen, ["ce qui vient d'être tapé"], "the button is looked at again after typing, whatever the disk answers");
  }
  // nothing typed, nothing to look at
  const idle = { openNote: { id: "a", notes: "" }, dirty: false, saveTurn: 0, noteSaveTimer: null, clearTimeout() {}, updateSynthPill() { throw new Error("looked at"); } };
  vm.runInNewContext(save, idle);
  await idle.saveNow();
  console.log("synth-pill: ok");
})().catch((e) => { console.error(e); process.exit(1); });
