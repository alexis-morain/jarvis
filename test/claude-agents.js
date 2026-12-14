// Plain node check of claude-agents.js (#353): the user's ~/.claude/agents and each project's .claude/agents, read only.
// Run: node test/claude-agents.js
const assert = require("assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const ca = require("../claude-agents");

const home = fs.mkdtempSync(path.join(os.tmpdir(), "jarvis-ca-"));
try {
  const proj = path.join(home, "work", "site");
  fs.mkdirSync(path.join(home, ".claude", "agents"), { recursive: true });
  fs.mkdirSync(path.join(proj, ".claude", "agents"), { recursive: true });
  fs.writeFileSync(path.join(home, ".claude.json"), JSON.stringify({ projects: { [proj]: {}, [path.join(home, "gone")]: {} } }));
  fs.writeFileSync(path.join(home, ".claude", "agents", "relecteur.md"), "---\nname: relecteur\ndescription: \"Relit le code\"\n---\nTu relis le code.\n");
  fs.writeFileSync(path.join(home, ".claude", "agents", "vide.md"), "");
  fs.writeFileSync(path.join(home, ".claude", "agents", "notes.txt"), "pas un agent");
  fs.writeFileSync(path.join(proj, ".claude", "agents", "seo.md"), "# SEO\nTu optimises les pages.");
  const list = ca.scan({ home, env: {} });
  assert.deepStrictEqual(list.map((x) => [x.name, x.scope]), [["relecteur", ""], ["seo", "site"]]);
  assert.strictEqual(list[0].file, path.join("~", ".claude", "agents", "relecteur.md"));
  assert.strictEqual(list[0].persona, "Relit le code\n\nTu relis le code.");
  assert.strictEqual(list[0].description, "Relit le code");
  console.log("claude-agents: ok");
} finally { fs.rmSync(home, { recursive: true, force: true }); }
