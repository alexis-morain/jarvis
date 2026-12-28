// Plain node check of public/slash-menu.js: which savoir-faire "/" offers. Run: node test/slash-menu.js
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ctx = { window: {}, document: { getElementById: () => null } };
vm.createContext(ctx);
vm.runInContext(fs.readFileSync(path.join(__dirname, "..", "public", "slash-menu.js"), "utf8"), ctx);
const skills = [
  { id: "relance", name: "Relance", blocked: "" },
  { id: "compte-rendu", name: "Compte rendu", blocked: "" },
  { id: "resume", name: "Résumé d'un rendu", blocked: "" },
  { id: "refuse", name: "Refusé", blocked: "contenu suspect" },
];
const ids = (t) => Array.from(ctx.window.SlashMenu.find(skills, t), (s) => s.id);
assert.deepStrictEqual(ids("/"), ["relance", "compte-rendu", "resume"], "a refused one is not offered");
assert.deepStrictEqual(ids("/re"), ["relance", "resume", "compte-rendu"], "those that start with it first");
assert.deepStrictEqual(ids("/RÉS"), ["resume"], "neither case nor accents matter");
for (const t of ["", "re", "/compte-rendu la suite", "/Users/moi", "un / deux"]) assert.deepStrictEqual(ids(t), [], t);
console.log("ok");
