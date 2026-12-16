// The header of a Markdown file (SKILL.md, a Claude Code agent or command): "---", "key: value" lines, "---", then
// the body (#446). One reader for the page (import of .md files: casquettes-ui.js, agents-ui.js) and the server
// (scan of ~/.claude: casquettes.js, claude-agents.js). It reads the part of YAML these files use: plain or quoted
// values, values continued on indented lines, and block values "key: >" (folded into one paragraph per blank line)
// or "key: |" (lines kept), with their -, + and indent variants. Anything else is ignored, never an error.
(function (root) {
  const BLOCK_RE = /^([|>])([+-]?)(\d?)([+-]?)\s*(?:#.*)?$/;
  const unquote = (v) => {
    const m = v.match(/^"((?:[^"\\]|\\.)*)"\s*(?:#.*)?$/);
    if (m) return m[1].replace(/\\n/g, "\n").replace(/\\t/g, "\t").replace(/\\(["\\/])/g, "$1");
    const q = v.match(/^'((?:[^']|'')*)'\s*(?:#.*)?$/);
    if (q) return q[1].replace(/''/g, "'");
    return v.replace(/\s+#.*$/, "");
  };
  const indentOf = (line) => line.match(/^[ \t]*/)[0].length;

  function parse(text) {
    const clean = String(text == null ? "" : text).replace(/^﻿/, "").replace(/\r\n?/g, "\n");
    const m = clean.match(/^---[ \t]*\n([\s\S]*?)\n---[ \t]*(?:\n([\s\S]*))?$/);
    if (!m) return { meta: {}, body: clean.trim() };
    const lines = m[1].split("\n");
    const meta = {};
    for (let i = 0; i < lines.length; i++) {
      const f = lines[i].match(/^([\w-]+):(?:[ \t]+(.*?))?[ \t]*$/);
      if (!f) continue;
      const key = f[1].toLowerCase();
      const raw = f[2] || "";
      // the lines that belong to this key: indented (or blank) until the next key at the margin
      const more = [];
      while (i + 1 < lines.length && (lines[i + 1].trim() === "" || indentOf(lines[i + 1]) > 0)) more.push(lines[++i]);
      while (more.length && more[more.length - 1].trim() === "") more.pop();
      const block = raw.match(BLOCK_RE);
      if (block) {
        const pad = Math.min(...more.filter((l) => l.trim()).map(indentOf), Infinity);
        const body = more.map((l) => (l.trim() ? l.slice(pad === Infinity ? 0 : pad) : ""));
        if (block[1] === "|") meta[key] = body.join("\n").trim();
        else {
          // folded: lines of a paragraph join with a space, a blank line starts a new paragraph
          const paras = [];
          let cur = [];
          for (const l of body) { if (l.trim()) cur.push(l.trim()); else if (cur.length) { paras.push(cur.join(" ")); cur = []; } }
          if (cur.length) paras.push(cur.join(" "));
          meta[key] = paras.join("\n");
        }
        continue;
      }
      // a plain value may go on over indented lines: they join with a space
      const value = [raw, ...more.map((l) => l.trim())].filter(Boolean).join(" ");
      meta[key] = unquote(value.trim());
    }
    return { meta, body: (m[2] || "").trim() };
  }

  // A description as the skill list and the model's index need it: one line, no leftover YAML marker.
  // too long: cut after a whole word, with "…" (#554)
  const cut = (t, max) => {
    if (t.length <= max) return t;
    const part = t.slice(0, max - 1), space = part.lastIndexOf(" ");
    return (space > max / 2 && t[max - 1] !== " " ? part.slice(0, space) : part).replace(/[\s,;:.(–-]+$/, "") + "…";
  };
  const oneLine = (s, max) => {
    const t = String(s == null ? "" : s).replace(/\s+/g, " ").trim();
    return BLOCK_RE.test(t) ? "" : cut(t, max || 10000);
  };

  const api = { parse, oneLine, BLOCK_RE };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  else root.Frontmatter = api;
})(typeof window !== "undefined" ? window : this);
