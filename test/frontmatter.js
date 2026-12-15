// Plain node check of #446 and #447: the header of a SKILL.md or an agent .md read whole (descriptions on several
// lines with > or |), one imported file = one skill, and the skills imported before repaired once.
// Run: node test/frontmatter.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const fm = require("../public/frontmatter");

// ---- the reader ----
const folded = fm.parse("---\nname: seo-expert\ndescription: >\n  Référencement d'un site :\n  mots-clés et titres.\n\n  Second paragraphe.\nallowed-tools: Read\n---\n# Consigne\nTu es expert.\n");
assert.strictEqual(folded.meta.name, "seo-expert");
assert.strictEqual(folded.meta.description, "Référencement d'un site : mots-clés et titres.\nSecond paragraphe.", "> folds the lines of a paragraph");
assert.strictEqual(folded.meta["allowed-tools"], "Read", "the next key is read after the block");
assert.strictEqual(folded.body, "# Consigne\nTu es expert.");

const literal = fm.parse("---\r\ndescription: |-\r\n    ligne 1\r\n      ligne 2 en retrait\r\nname: \"Relecteur\"\r\n---\r\nCorps\r\n");
assert.strictEqual(literal.meta.description, "ligne 1\n  ligne 2 en retrait", "| keeps the lines and the inner indent (CRLF too)");
assert.strictEqual(literal.meta.name, "Relecteur", "a quoted value");
assert.strictEqual(literal.body, "Corps");

for (const marker of [">", ">-", ">+", "|", "|+", ">2", "| # commentaire"]) {
  const r = fm.parse(`---\nname: x\ndescription: ${marker}\n  Quand une page doit être relue.\n---\nCorps`);
  assert.strictEqual(r.meta.description, "Quand une page doit être relue.", "variant " + marker);
}
// a plain value continued on indented lines, and single quotes
const plain = fm.parse("---\ndescription: Quand un texte\n  doit être relu\nname: 'L''expert'\n---\nB");
assert.strictEqual(plain.meta.description, "Quand un texte doit être relu");
assert.strictEqual(plain.meta.name, "L'expert");
// no header, an empty block, a BOM
assert.deepStrictEqual(fm.parse("Juste un texte."), { meta: {}, body: "Juste un texte." });
assert.strictEqual(fm.parse("---\ndescription: >\nname: y\n---\nB").meta.description, "", "an empty block is empty, never \">\"");
assert.strictEqual(fm.parse("﻿---\nname: z\n---\nB").meta.name, "z");
// one line for the lists and the model's index, never a leftover marker
assert.strictEqual(fm.oneLine("a\n  b\tc", 120), "a b c");
assert.strictEqual(fm.oneLine(">", 120), "");
assert.strictEqual(fm.oneLine("|-", 120), "");
assert.strictEqual(fm.oneLine("x".repeat(200), 120).length, 120);

// ---- the Claude Code agents use the same reader ----
const claudeAgents = require("../claude-agents");
assert.strictEqual(claudeAgents.parse("---\nname: a\ndescription: >\n  Revoit le code.\n---\nTu relis.").meta.description, "Revoit le code.");

// ---- casquettes.js: one file = one skill, re-import, repair of the old ones ----
const dir = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-skills-"));
const old = [
  { id: "seo", name: "SEO", about: ">", consigne: "x", icon: "🔎", agents: ["jarvis"], model: null },
  { id: "long-guide", name: "Long guide", about: "Un guide.", consigne: "A".repeat(3500), icon: "", agents: [], model: null },
  { id: "long-guide-suite-2", name: "Long guide · suite 2", about: "", consigne: "B".repeat(3500), icon: "", agents: [], model: null },
  { id: "long-guide-suite-3", name: "Long guide · suite 3", about: "", consigne: "C".repeat(1000), icon: "", agents: [], model: null },
  { id: "un-guide-au-nom-tres-tres-long-pour", name: "Un guide au nom très très long pour voir", about: "", consigne: "D".repeat(3499), icon: "", agents: [], model: null },
  { id: "un-guide-au-nom-tres-tres-long-pour-suite-2", name: "Un guide au nom très très long · suite 2", about: "", consigne: "E", icon: "", agents: [], model: null },
  { id: "orphelin-suite-2", name: "Orphelin · suite 2", about: "", consigne: "F", icon: "", agents: [], model: null },
];
fs.writeFileSync(path.join(dir, "casquettes.json"), JSON.stringify({ items: old }));
const casquettes = require("../casquettes");
casquettes.init({ dataDir: dir });
const names = casquettes.all().map((c) => c.name);
assert.deepStrictEqual(names, ["Long guide", "Orphelin · suite 2", "SEO", "Un guide au nom très très long pour voir"], "the parts went back into their skill: " + names.join(", "));
assert.strictEqual(casquettes.get("seo").about, "", "a \">\" description is emptied");
assert.strictEqual(casquettes.get("long-guide").consigne, "A".repeat(3500) + "B".repeat(3500) + "C".repeat(1000), "joined in order, nothing lost");
assert.strictEqual(casquettes.get("un-guide-au-nom-tres-tres-long-pour").consigne, "D".repeat(3499) + "\nE", "a part shorter than 3 500 lost a line break: put back");
assert.ok(JSON.parse(fs.readFileSync(path.join(dir, "casquettes.json"), "utf8")).items.length === 4, "the repair is written once");

// a long file stays one skill, up to CONSIGNE_MAX, and says when it was cut
let r = casquettes.create({ name: "Très long", about: "Long.", consigne: "G".repeat(9000) });
assert.ok(r.casquette && !r.truncated);
assert.strictEqual(casquettes.get("tres-long").consigne.length, 9000);
r = casquettes.create({ name: "Trop long", consigne: "H".repeat(casquettes.CONSIGNE_MAX + 5) });
assert.strictEqual(r.truncated, true);
assert.strictEqual(casquettes.get("trop-long").consigne.length, casquettes.CONSIGNE_MAX);
// importing the same file again updates it, the user's icon and agents kept
r = casquettes.create({ name: "SEO", about: "Référencement d'un site.", consigne: "Tu es expert SEO.", reimport: true });
assert.strictEqual(r.updated, true);
const seo = casquettes.get("seo");
assert.deepStrictEqual([seo.about, seo.consigne, seo.icon, seo.agents], ["Référencement d'un site.", "Tu es expert SEO.", "🔎", ["jarvis"]]);
// without reimport, the same name is still refused
assert.strictEqual(casquettes.create({ name: "SEO", consigne: "x" }).error, "Un skill porte déjà ce nom.");

// the scan of ~/.claude reads a multi-line description whole
const claudeDir = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-claude-"));
fs.mkdirSync(path.join(claudeDir, "skills", "relecture"), { recursive: true });
fs.writeFileSync(path.join(claudeDir, "skills", "relecture", "SKILL.md"), "---\nname: relecture\ndescription: >-\n  Relit un texte\n  sans changer le ton.\n---\nTu corriges.\n");
process.env.CLAUDE_CONFIG_DIR = claudeDir;
const scan = casquettes.scanClaude();
assert.strictEqual(scan.items.length, 1);
assert.strictEqual(scan.items[0].about, "Relit un texte sans changer le ton.");
console.log("frontmatter: ok");
