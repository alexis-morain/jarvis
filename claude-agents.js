// Claude Code agents on this computer (#353): ~/.claude/agents/*.md (the user's own) and <project>/.claude/agents/*.md
// for every project listed in ~/.claude.json. Read only, never written; the page then imports the ones ticked.
// Each file is a Markdown body with an optional frontmatter (name, description), like the .md the page already imports.
const fs = require("fs");
const os = require("os");
const path = require("path");

const MAX_FILES = 100, MAX_SIZE = 200 * 1024, MAX_PROJECTS = 200;

function dirs({ home = os.homedir(), env = process.env } = {}) {
  const base = env.CLAUDE_CONFIG_DIR || home;
  const out = [{ dir: path.join(base, ".claude", "agents"), scope: "" }];
  try {
    const j = JSON.parse(fs.readFileSync(path.join(base, ".claude.json"), "utf8"));
    for (const p of Object.keys(j.projects || {}).slice(0, MAX_PROJECTS)) out.push({ dir: path.join(p, ".claude", "agents"), scope: path.basename(p) || p });
  } catch (_) {}
  return out;
}

function parse(text) {
  const clean = String(text || "").replace(/^﻿/, "").replace(/\r\n/g, "\n");
  const m = clean.match(/^---\s*\n([\s\S]*?)\n---\s*\n?([\s\S]*)$/);
  const meta = {};
  if (!m) return { meta, body: clean.trim() };
  for (const line of m[1].split("\n")) {
    const f = line.match(/^([\w-]+):\s*(.*?)\s*$/);
    if (f) meta[f[1].toLowerCase()] = f[2].replace(/^(?:"(.*)"|'(.*)')$/, (_, a, b) => a ?? b ?? "");
  }
  return { meta, body: m[2].trim() };
}

// [{ file (shown with ~), scope ("" = the user's own, else the project folder's name), name, description, persona }]
function scan(o = {}) {
  const home = o.home || os.homedir();
  const shown = (f) => (f.startsWith(home) ? "~" + f.slice(home.length) : f);
  const out = [], seen = new Set();
  for (const { dir, scope } of dirs(o)) {
    let names;
    try { names = fs.readdirSync(dir); } catch (_) { continue; }
    for (const n of names.filter((x) => /\.md$/i.test(x)).sort()) {
      if (out.length >= MAX_FILES) return out;
      const f = path.join(dir, n);
      let real;
      try { real = fs.realpathSync(f); const st = fs.statSync(real); if (!st.isFile() || st.size > MAX_SIZE || seen.has(real)) continue; } catch (_) { continue; }
      seen.add(real);
      const { meta, body } = parse(fs.readFileSync(real, "utf8"));
      const name = String(meta.name || n.replace(/\.md$/i, "")).trim().slice(0, 40);
      const persona = [meta.description, body].filter(Boolean).join("\n\n").trim();
      if (!name || !persona) continue;
      out.push({ file: shown(f), scope, name, description: String(meta.description || "").slice(0, 300), persona });
    }
  }
  return out;
}

module.exports = { scan, dirs, parse };
