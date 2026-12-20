// Plain node check of public/style.css: colors come from the token block at the top of the file.
// - a color equal to a palette token must be written var(--…), not as a raw value;
// - no new raw color: the ones still raw (close to the palette, not in it) are listed below.
//   Aligning one of them on a token removes it from the list.
// Run: node test/style-tokens.js
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const css = fs.readFileSync(path.join(__dirname, "..", "public", "style.css"), "utf8").replace(/\r\n/g, "\n");
const END = "/* ===== Fin des tokens ===== */";
const cut = css.indexOf(END);
assert.ok(cut > 0, "token block (ending with " + END + ") must be at the top of style.css");
const tokens = css.slice(0, cut);
const rules = css.slice(cut + END.length).replace(/\/\*[\s\S]*?\*\//g, "");

const norm = (c) => {
  c = c.toLowerCase().replace(/\s+/g, "");
  if (/^#[0-9a-f]{3}$/.test(c)) c = "#" + [...c.slice(1)].map((x) => x + x).join("");
  return c.replace(/([(,])\./g, "$10.").replace(/(\.\d*?)0+\)$/, "$1)").replace(/\.\)$/, ")");
};
const COLOR = /#[0-9a-fA-F]{3,8}\b|rgba?\([^)]*\)/g;

const palette = new Map();
for (const [, name, value] of tokens.matchAll(/(--couleur-[a-z0-9-]+):\s*([^;]+);/g)) palette.set(norm(value), name);
assert.ok(palette.size > 40, "palette tokens not found in the token block");

const STILL_RAW = new Set([
  "#000", "#10b981", "#1d1b2e", "#26a05f", "#2d2647", "#4a4560", "#4b2fc9", "#5b3fd9", "#5d5470", "#5d5775",
  "#6e6785", "#7c5cff", "#b5561b", "#b9b4c8", "#c2532a", "#c4bbd6",
  "#c4c4d4", "#c9baf7", "#d98a3d", "#d9cdfb", "#d9cffc", "#e3f6ec", "#e7defd", "#e7e0ff", "#e8e3ff", "#ece6fd",
  "#eee9f8", "#eee9ff", "#f1ecfb", "#f1edfc", "#f1eef8", "#f3eefe", "#f3effd", "#f5f1ff", "#f6f3fb", "#f7f5fc", "#f8f6ff", "#faf8fe",
  "#fbfaff", "#fde8e8", "#ffc9a6", "#ffd9c7", "#ffdcc4", "#ffe0d1", "#fff1e6", "#fff1ea", "#fff3ea",
  "rgba(108,63,232,0.25)", "rgba(124,77,255,0.07)", "rgba(124,77,255,0.1)", "rgba(124,77,255,0.28)", "rgba(124,92,255,0.07)",
  "rgba(124,92,255,0.08)", "rgba(124,92,255,0.12)", "rgba(124,92,255,0.15)", "rgba(124,92,255,0.3)", "rgba(124,92,255,0.35)",
  "rgba(220,60,60,0.5)", "rgba(236,96,142,0.07)", "rgba(253,251,255,0.95)", "rgba(255,146,64,0.06)", "rgba(255,146,64,0.07)",
  "rgba(255,146,64,0.15)", "rgba(255,255,255,0.18)", "rgba(255,255,255,0.3)", "rgba(255,255,255,0.9)", "rgba(255,255,255,0.82)",
  "rgba(30,160,90,0.5)", "rgba(31,24,53,0.05)", "rgba(31,24,53,0.06)", "rgba(31,24,53,0.07)", "rgba(31,24,53,0.14)",
  "rgba(40,20,90,0.1)", "rgba(40,20,90,0.14)", "rgba(40,20,90,0.22)", "rgba(40,20,90,0.06)", "rgba(42,33,64,0.15)",
  "rgba(90,47,214,0.12)", "rgba(90,47,214,0.06)", "rgba(90,47,214,0.14)", "rgba(90,47,214,0.18)",
].map(norm));

const shouldBeToken = [], unknown = [];
let line = 1, last = 0;
for (const m of rules.matchAll(COLOR)) {
  const c = norm(m[0]);
  line += (rules.slice(last, m.index).match(/\n/g) || []).length; last = m.index;
  if (palette.has(c)) shouldBeToken.push(`${m[0]} → var(${palette.get(c)}) (about line ${line} after the token block)`);
  else if (!STILL_RAW.has(c)) unknown.push(`${m[0]} (about line ${line} after the token block)`);
}
assert.deepStrictEqual(shouldBeToken, [], "use the token instead of the raw value:\n" + shouldBeToken.join("\n"));
assert.deepStrictEqual(unknown, [], "new raw color: add a token in Penpot and in the token block, or use an existing one:\n" + unknown.join("\n"));
console.log("style-tokens: ok (" + palette.size + " palette colors)");
